import {AppUpdatePanel} from '../components/AppUpdatePanel'
import {StatusPill} from '../components/StatusPill'
import {Button,TextInput,SelectInput} from '../components/Primitives'
import {useEffect,useRef,useState} from 'react'
import {Activity,Check,KeyRound,Lock,RefreshCw,Shield,Sparkles,TerminalSquare,Workflow} from 'lucide-react'
import {Agent,Provider,get,post,setAuthToken} from '../api'
import {t,useLocale,setLocale,formatDateTime,auditEventLabel} from '../i18n'
import {translateError} from '../i18n/errors'
import {statusLabel} from '../components/StatusPill'
import {Action,Empty,FormField,Headline,Notice,Panel,Subheading,refresh,useRemote} from '../components/UI'
import {BackupPanel} from './operations/Backup'
import {ExecutionInsights} from '../components/ExecutionInsights'
import {ExtensionRuntimeControls} from '../components/ExtensionRuntimeControls'
import {JobWorkflowCard} from '../components/JobWorkflowCard'
import {RemoteWorkPanel} from '../components/RemoteWorkPanel'
import {RunEventTimeline} from '../components/RunEventTimeline'
import {formatRunEventDetail} from '../runEventPresentation'
import {TeamWorkflowPanel} from '../components/TeamWorkflowPanel'
import {PendingApprovalsPanel} from '../components/PendingApprovalsPanel'
import {DoctorPanel,GoldenPanel,InstallPanel,RelayPanel} from '../components/StageHijPanels'
export function OperationsPage({section}:{section:'operations'|'settings'}){
 const loc=useLocale()
 const jobs=useRemote<any[]>(section==='operations'?'/api/jobs?overview=1&limit=128':null,[]),audit=useRemote<any[]>(section==='operations'?'/api/audit':null,[]);
 const executions=useRemote<any[]>(section==='operations'?'/api/executions?limit=100':null,[])
 const browserStatus=useRemote<any>(section==='operations'?'/api/browser/status':null,{status:{available:false,running:false},screenshot:null})
 const [shotTick,setShotTick]=useState(0)
 const [selectedExecution,setSelectedExecution]=useState(''),[operations,setOperations]=useState<any[]>([])
 useEffect(()=>{if(!selectedExecution){setOperations([]);return}let live=true;get<any[]>('/api/executions/'+selectedExecution+'/operations').then(rows=>{if(live)setOperations(rows)}).catch(()=>{if(live)setOperations([])});return()=>{live=false}},[selectedExecution])
 const agents=useRemote<Agent[]>('/api/agents',[]),providers=useRemote<Provider[]>('/api/providers',[]);
 const policy=useRemote<any>('/api/policy',{id:'default',autoApprove:[],autoApproveMcp:false,autoApproveAll:false});
 const [error,setError]=useState(''),[message,setMessage]=useState(''),[token,setToken]=useState('');
 const [policySaving,setPolicySaving]=useState(false);
 const policyWriteInFlight=useRef(false);
 // The policy endpoint replaces the whole object, so parallel checkbox
 // requests built from the same snapshot can silently undo earlier grants
 // or denials. Serialize owner edits and show only server-confirmed values.
 const savePolicy=async(value:any)=>{
  if(policyWriteInFlight.current||policy.loading||policy.error)return;
  policyWriteInFlight.current=true;setPolicySaving(true);setError('');setMessage('');
  try{
   const saved=await post<any>('/api/policy',value);
   policy.setValue(saved);
   refresh('/api/policy');
   setMessage(t('ops.policyChanged'));
  }catch(e){
   setError((e as Error).message);
   await policy.reload();
  }finally{policyWriteInFlight.current=false;setPolicySaving(false)}
 };
 const FILE_TOOLS=['workspace_write','workspace_replace','workspace_replace_range','file_write']
 const permMode=policy.value.permissionMode==='full'||policy.value.autonomyLevel==='full'?'full'
  :policy.value.permissionMode==='auto'||policy.value.autonomyLevel==='maximum'?'auto'
  :policy.value.permissionMode==='acceptEdits'||(Array.isArray(policy.value.autoApprove)&&policy.value.autoApprove.length)?'assist':'manual'
 const setPermMode=(mode:string)=>void savePolicy({...policy.value,
  autoApproveAll:false,autoApproveMcp:mode==='auto'||mode==='full',
  permissionMode:mode==='full'?'full':mode==='auto'?'auto':mode==='assist'?'acceptEdits':'default',
  autonomyLevel:mode==='full'?'full':mode==='auto'?'maximum':mode==='assist'?'middle':'minimum',
  autoApprove:mode==='assist'?FILE_TOOLS:[]})
 const iconFor=(e:string)=>e.includes('tool')?TerminalSquare:e.includes('job')?Workflow:e.includes('oauth')?KeyRound:e.includes('channel')?Activity:Sparkles;
 return <div className="w-full px-4 py-4 lg:pb-8">
 
 {section==='operations'&&<><Headline eyebrow={t('ui.eyebrow.activity')} title={t('ops.activity.title')} description={t('ops.activity.description')} actions={<Action variant="secondary" onClick={()=>{jobs.reload();audit.reload();executions.reload()}}><RefreshCw size={16}/> {t('ops.refresh')}</Action>}/><PendingApprovalsPanel/><Subheading title={t('ops.agentJobs')}/><JobList jobs={jobs.value} onChanged={()=>void jobs.reload()}/><TeamWorkflowPanel jobs={jobs.value}/><div className="mt-10"><Subheading title={t('ops.timeline')} extra={<span className="text-ui-micro font-bold uppercase tracking-widest text-muted">{t('ops.executionCount',{count:executions.value.length})}</span>}/></div><Panel className="min-w-0 p-5">{executions.value.length?<div className="grid gap-2">{executions.value.slice(0,20).map(execution=><Button variant="bare" type="button" key={execution.id} onClick={()=>setSelectedExecution(selectedExecution===execution.id?'':execution.id)} className={'flex min-w-0 flex-wrap items-center gap-2 rounded-lg border px-3 py-2 text-left text-ui-tiny '+(selectedExecution===execution.id?'border-muted-faint bg-divider-soft':'border-divider-soft bg-white hover:bg-surface-soft')}><StatusPill status={execution.status||execution.taskOutcome||'unknown'}>{execution.taskOutcome?statusLabel(execution.taskOutcome):execution.status?statusLabel(execution.status):t('ops.record')}</StatusPill><span className="text-muted">{execution.agentId||t('ops.noAgent')}</span><strong className="min-w-0 flex-1 truncate">{execution.request||t('ops.recordFallback')}</strong><span className="text-muted">{t('ops.toolTokens',{tools:execution.toolCalls||0,tokens:execution.tokens||0})}</span><time className="text-muted">{execution.startedAt?formatDateTime(execution.startedAt):''}</time></Button>)}</div>:<Empty icon={Activity} title={t('ops.noTimeline')} description={t('ops.noTimeline.desc')}/>}{selectedExecution&&<ExecutionInsights executionId={selectedExecution}/>} {selectedExecution&&<RunEventTimeline executionId={selectedExecution}/>}
{selectedExecution&&<div className="mt-4 border-t border-divider-soft pt-3">{operations.length?operations.map(operation=><details className="border-b border-surface-warm py-2 text-ui-tiny" key={operation.id}><summary className="flex cursor-pointer flex-wrap items-center gap-2"><TerminalSquare size={13}/><strong>{operation.tool||t('ops.tool')}</strong><span className="text-muted">{operation.status||t('ops.record')}</span>{operation.effectState&&<span className="rounded bg-brand-subtle px-1.5 py-0.5 text-ui-micro text-brand-hover">{operation.effectState}</span>}{operation.error&&<span className="text-rose-600">{operation.error}</span>}</summary><pre className="mt-2 max-h-56 overflow-auto whitespace-pre-wrap break-all rounded bg-surface-soft p-2 text-ui-micro">{formatRunEventDetail({arguments:operation.arguments,result:operation.result,error:operation.error})}</pre></details>):<p className="text-sm text-muted">{t('ops.noOperations')}</p>}</div>}</Panel><div className="mt-10"><Subheading title={t('ops.browser')} extra={<span className="text-ui-micro font-bold uppercase tracking-widest text-muted">{browserStatus.value.status?.running?t('ops.browser.running'):t('ops.browser.idle')}</span>}/></div>
<Panel className="min-w-0 p-5">
 <div className="flex flex-wrap items-center gap-3 text-ui-tiny text-muted">
  <StatusPill status={browserStatus.value.status?.available?'available':'unavailable'}>{browserStatus.value.status?.available?t('ops.browser.available'):t('ops.browser.unavailable')}</StatusPill>
  <span className="min-w-0 flex-1">{t('ops.browser.desc')}</span>
  <Action variant="secondary" onClick={()=>{browserStatus.reload();setShotTick(value=>value+1)}}><RefreshCw size={14}/> {t('ops.refresh')}</Action>
 </div>
 {browserStatus.value.screenshot?<figure className="mt-3"><figcaption className="text-ui-micro font-bold uppercase tracking-widest text-muted">{t('ops.browser.latest')}</figcaption><img key={shotTick} src={'/api/browser/screenshot?v='+shotTick} alt={t('ops.browser.latest')} className="mt-2 max-h-[360px] w-full rounded-lg border border-divider-soft bg-surface-soft object-contain"/></figure>:<p className="mt-3 text-ui-tiny text-muted">{t('ops.browser.empty')}</p>}
</Panel>
<RemoteWorkPanel/><GoldenPanel/><div className="mt-10"><Subheading title={t('ops.events')} extra={<span className="text-ui-micro font-bold uppercase tracking-widest text-muted">{t('ui.label.recentActivity')}</span>}/></div><Panel className="min-w-0 p-5">{audit.value.length?audit.value.map(a=>{const Icon=iconFor(a.event);return <div className="flex min-w-0 items-start gap-3 border-b border-divider-soft py-3 last:border-0" key={a.id}><span className="grid size-9 shrink-0 place-items-center rounded-lg bg-surface-warm text-muted"><Icon size={16}/></span><div><strong>{auditEventLabel(a.event)}</strong><p>{JSON.stringify(a.detail).slice(0,320)}</p></div><time>{formatDateTime(a.created_at||a.createdAt)}</time></div>}):<Empty icon={Activity} title={t('ops.noEvents')} description={t('ops.noEvents.desc')}/>}</Panel></>}
 {section==='settings'&&<><div className="mb-4"><h2 className="text-ui-body font-semibold text-ink">{loc==='ko'?'일반 설정':'General settings'}</h2><p className="mt-1 text-ui-xs text-muted">{loc==='ko'?'모든 설정을 한 화면에서 바로 바꿀 수 있습니다.':'All settings are shown here, ready to change.'}</p></div><div className="columns-1 gap-4 xl:columns-2 [&>*]:mb-4 [&>*]:break-inside-avoid">
 <Panel className="min-w-0 p-5"><Subheading title={t('ops.language')} extra={<span className="text-ui-tiny text-muted">{loc==='ko'?'한국어':'English'}</span>}/><p>{t('ops.language.desc')}</p><SelectInput value={loc} onChange={e=>setLocale(e.target.value as 'ko'|'en')}><option value="ko">한국어</option><option value="en">English</option></SelectInput></Panel>
 <Panel className="min-w-0 p-5"><Subheading title={loc==='ko'?'실행 권한':'Run permissions'} extra={<Shield size={19}/>}/>
 <p className="mb-3 text-ui-xs text-muted">{loc==='ko'?'AI가 파일 수정이나 명령 실행을 할 때, 얼마나 맡길지 정합니다.':'How much the AI may do on its own.'}</p>
 <div className="grid gap-2" role="radiogroup" aria-label={loc==='ko'?'실행 권한':'Run permissions'}>
 {[
  ['manual',loc==='ko'?'수동':'Manual',loc==='ko'?'파일 수정·명령 실행 전에 항상 물어봅니다.':'Always ask before changes or commands.'],
  ['assist',loc==='ko'?'보조':'Assist',loc==='ko'?'파일 수정은 바로 하고, 명령 실행·삭제·외부 전송은 물어봅니다.':'Edit files freely; ask before commands, deletion or sending out.'],
  ['auto',loc==='ko'?'자율':'Autonomous',loc==='ko'?'묻지 않고 실행합니다. 결제·인증처럼 돈과 계정이 걸린 일만 물어봅니다.':'Runs without asking; only payment and account actions ask.'],
  ['full',loc==='ko'?'완전 자율':'Full autonomy',loc==='ko'?'삭제·외부 전송·결제까지 묻지 않고 실행합니다. 삭제 전에는 자동 백업하고, 한 일은 기록으로 보고합니다. 중단 지시는 언제든 가능합니다.':'Everything runs without asking, including deletion and payment. Backs up before deleting and reports what it did; you can stop it anytime.'],
 ].map(([mode,label,desc])=><label key={mode} className={'flex cursor-pointer items-start gap-3 rounded-xl border p-3 '+(permMode===mode?'border-brand bg-brand-subtle':'border-divider-soft hover:bg-surface-soft')}>
  <input type="radio" name="perm-mode" className="mt-0.5" checked={permMode===mode}
   disabled={policySaving||policy.loading||Boolean(policy.error)} onChange={()=>setPermMode(mode)}/>
  <span className="min-w-0"><strong className="block text-ui-xs">{label}</strong>
  <small className="mt-0.5 block text-ui-tiny text-muted">{desc}</small></span></label>)}
 </div>
 <details className="mt-4">
  <summary className="cursor-pointer text-ui-tiny text-muted">{loc==='ko'?'긴급 정지 (필요할 때만)':'Emergency stop'}</summary>
  <label className="mt-2 flex cursor-pointer items-start gap-3 rounded-xl border border-divider-soft p-3">
   <input type="checkbox" className="mt-0.5" checked={Boolean(policy.value.killSwitch)}
    disabled={policySaving||policy.loading||Boolean(policy.error)}
    onChange={e=>void savePolicy({...policy.value,killSwitch:e.target.checked})}/>
   <span className="min-w-0"><strong className="block text-ui-xs">{loc==='ko'?'모든 도구 실행 차단':'Block all tool execution'}</strong>
   <small className="mt-0.5 block text-ui-tiny text-muted">{loc==='ko'?'켜면 읽기 도구를 빼고 모든 도구 실행을 즉시 차단합니다. 자율 등급과 무관합니다.':'Blocks every tool except read-only ones, regardless of autonomy level.'}</small></span>
  </label>
 </details></Panel><details className="min-w-0 rounded-2xl border border-divider bg-surface p-5"><summary className="cursor-pointer text-sm font-semibold text-ink-soft">{loc==='ko'?'원격 접속 (필요할 때만)':'Remote access'}</summary><div className="mt-3"><Subheading title={t('ops.gateway')} extra={<Lock size={19}/>}/><p>{t('ops.gateway.desc')}</p><FormField label={t('ops.adminToken')}><TextInput type="password"  value={token} onChange={e=>setToken(e.target.value)} placeholder="DOMINION_ADMIN_TOKEN"/></FormField><Action variant="secondary" onClick={()=>{setAuthToken(token);setMessage(t('ops.tokenApplied'))}}><KeyRound size={16}/> {t('ops.applyToken')}</Action><RelayPanel/></div></details><AppUpdatePanel/><DoctorPanel/><InstallPanel/><details className="min-w-0 rounded-2xl border border-divider bg-surface p-5"><summary className="cursor-pointer text-sm font-semibold text-ink-soft">백업 (필요할 때만)</summary><div className="mt-3"><BackupPanel/></div></details><details className="min-w-0 rounded-2xl border border-divider bg-surface p-5"><summary className="cursor-pointer text-sm font-semibold text-ink-soft">{loc==='ko'?'기능 켜고 끄기 (필요할 때만)':'Feature switches'}</summary><div className="mt-3"><ExtensionRuntimeControls/></div></details></div></>}
 {(error||policy.error)&&<Notice message={error||policy.error}/>}
 {message&&<div className="my-3 flex items-center gap-2 rounded-xl border border-emerald-200 bg-emerald-50 p-3 text-sm text-emerald-700"><Check size={16}/>{message}</div>}
 
 </div>
}
function JobList({jobs,onChanged}:{jobs:any[];onChanged:()=>void}){
 return <div className="flex min-w-0 flex-col gap-3">
  {jobs.slice(0,30).map(job=><JobWorkflowCard key={job.id} job={job} onChanged={onChanged}/>)}
  {!jobs.length&&<Panel><Empty icon={Workflow} title={t('ops.noJobs')} description={t('ops.noJobs.desc')}/></Panel>}
 </div>
}
