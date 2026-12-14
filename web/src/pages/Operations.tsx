import {StatusPill} from '../components/StatusPill'
import {Button,TextInput,SelectInput} from '../components/Primitives'
import {lazy,Suspense,useEffect,useRef,useState} from 'react'
import {Activity,Check,KeyRound,Lock,RefreshCw,Shield,Sparkles,TerminalSquare,Workflow} from 'lucide-react'
import {Agent,Provider,get,post,setAuthToken} from '../api'
import {t,useLocale,setLocale,formatDateTime,auditEventLabel} from '../i18n'
import {translateError} from '../i18n/errors'
import {statusLabel} from '../components/StatusPill'
import {Action,Empty,FormField,Headline,Notice,Panel,Subheading,refresh,useRemote} from '../components/UI'
import {JobWorkflowCard} from '../components/JobWorkflowCard'
import {formatRunEventDetail} from '../runEventPresentation'
import {PendingApprovalsPanel} from '../components/PendingApprovalsPanel'
import {AccessibilityPanel,DoctorPanel,GoldenPanel,InstallPanel,RelayPanel} from '../components/StageHijPanels'
// Settings opens on the general tab and operations on the job list; every
// other panel loads when its tab/fold is first opened.
const AppUpdatePanel=lazy(()=>import('../components/AppUpdatePanel').then(module=>({default:module.AppUpdatePanel})))
const BackupPanel=lazy(()=>import('./operations/Backup').then(module=>({default:module.BackupPanel})))
const ExecutionRecord=lazy(()=>import('../components/ExecutionInsights').then(module=>({default:module.ExecutionRecord})))
const ExtensionRuntimeControls=lazy(()=>import('../components/ExtensionRuntimeControls').then(module=>({default:module.ExtensionRuntimeControls})))
const RemoteWorkPanel=lazy(()=>import('../components/RemoteWorkPanel').then(module=>({default:module.RemoteWorkPanel})))
const TeamWorkflowPanel=lazy(()=>import('../components/TeamWorkflowPanel').then(module=>({default:module.TeamWorkflowPanel})))
const QuarantinePanel=lazy(()=>import('../components/QuarantinePanel').then(module=>({default:module.QuarantinePanel})))
const SessionProfilesPanel=lazy(()=>import('../components/SessionProfilesPanel').then(module=>({default:module.SessionProfilesPanel})))
const SearchConnectPanel=lazy(()=>import('../components/SearchConnectPanel').then(module=>({default:module.SearchConnectPanel})))
const SdkIntegrationPanel=lazy(()=>import('./extensions/SdkIntegrationPanel').then(module=>({default:module.SdkIntegrationPanel})))
const HarnessPromptsPanel=lazy(()=>import('./memory/HarnessPromptsPanel').then(module=>({default:module.HarnessPromptsPanel})))
const AlgorithmManager=lazy(()=>import('./memory/AlgorithmManager').then(module=>({default:module.AlgorithmManager})))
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
 const [settingsTab,setSettingsTab]=useState<'general'|'features'|'remote'|'backup'|'system'|'advanced'>('general')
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
 // Same five modes and same labels as the chat permission picker, so one
 // policy never shows as two different choices on two screens.
 const permMode=policy.value.permissionMode==='plan'?'plan'
  :policy.value.permissionMode==='full'||policy.value.autonomyLevel==='full'?'full'
  :policy.value.permissionMode==='auto'||policy.value.autonomyLevel==='maximum'?'auto'
  :policy.value.permissionMode==='acceptEdits'||(Array.isArray(policy.value.autoApprove)&&policy.value.autoApprove.includes('workspace_write'))?'workspace':'request'
 const setPermMode=(mode:string)=>void savePolicy({...policy.value,
  autoApproveAll:false,autoApproveMcp:mode==='auto'||mode==='full',
  permissionMode:mode==='full'?'full':mode==='auto'?'auto':mode==='workspace'?'acceptEdits':mode==='plan'?'plan':'default',
  autonomyLevel:mode==='full'?'full':mode==='auto'?'maximum':'minimum',
  autoApprove:mode==='workspace'?FILE_TOOLS:mode==='request'?(Array.isArray(policy.value.autoApprove)?policy.value.autoApprove.filter((name:string)=>name!=='workspace_write'):[]):policy.value.autoApprove})
 const iconFor=(e:string)=>e.includes('tool')?TerminalSquare:e.includes('job')?Workflow:e.includes('oauth')?KeyRound:e.includes('channel')?Activity:Sparkles;
 return <div className={section==='settings'?'mx-auto w-full max-w-3xl bg-white px-4 py-4 lg:pb-8':'w-full px-4 py-4 lg:pb-8'}>
 
 {section==='operations'&&<><Headline title={t('ops.activity.title')} actions={<Action variant="secondary" onClick={()=>{jobs.reload();audit.reload();executions.reload()}}><RefreshCw size={16}/> {t('ops.refresh')}</Action>}/><PendingApprovalsPanel/><Subheading title={t('ops.agentJobs')}/><JobList jobs={jobs.value} onChanged={()=>void jobs.reload()}/><Suspense fallback={null}><TeamWorkflowPanel jobs={jobs.value}/></Suspense><div className="mt-6"><Subheading title={t('ops.timeline')} extra={<span className="text-ui-micro font-bold uppercase tracking-widest text-muted">{t('ops.executionCount',{count:executions.value.length})}</span>}/></div><Panel className="min-w-0 p-5">{executions.value.length?<div className="grid gap-2">{executions.value.slice(0,20).map(execution=><Button variant="bare" type="button" key={execution.id} onClick={()=>setSelectedExecution(selectedExecution===execution.id?'':execution.id)} className={'flex min-w-0 flex-wrap items-center gap-2 rounded-lg border px-3 py-2 text-left text-ui-tiny '+(selectedExecution===execution.id?'border-muted-faint bg-divider-soft':'border-divider-soft bg-white hover:bg-surface-soft')}><StatusPill status={execution.status||execution.taskOutcome||'unknown'}>{execution.taskOutcome?statusLabel(execution.taskOutcome):execution.status?statusLabel(execution.status):t('ops.record')}</StatusPill><span className="text-muted">{execution.agentId||t('ops.noAgent')}</span><strong className="min-w-0 flex-1 truncate">{execution.request||t('ops.recordFallback')}</strong><span className="text-muted">{t('ops.toolTokens',{tools:execution.toolCalls||0,tokens:execution.tokens||0})}</span><time className="text-muted">{execution.startedAt?formatDateTime(execution.startedAt):''}</time></Button>)}</div>:<Empty icon={Activity} title={t('ops.noTimeline')} description={t('ops.noTimeline.desc')}/>}{selectedExecution&&<Suspense fallback={null}><ExecutionRecord executionId={selectedExecution}/></Suspense>}
{selectedExecution&&<div className="mt-4 border-t border-divider-soft pt-3">{operations.length?operations.map(operation=><details className="border-b border-surface-warm py-2 text-ui-tiny" key={operation.id}><summary className="flex cursor-pointer flex-wrap items-center gap-2"><TerminalSquare size={13}/><strong>{operation.tool||t('ops.tool')}</strong><span className="text-muted">{operation.status?statusLabel(operation.status):t('ops.record')}</span>{operation.effectState&&<span className="rounded bg-brand-subtle px-1.5 py-0.5 text-ui-micro text-brand-hover">{statusLabel(operation.effectState)}</span>}{operation.error&&<span className="text-status-danger">{translateError(operation.error)}</span>}</summary><pre className="mt-2 max-h-56 overflow-auto whitespace-pre-wrap break-all rounded bg-surface-soft p-2 text-ui-micro">{formatRunEventDetail({arguments:operation.arguments,result:operation.result,error:operation.error})}</pre></details>):<p className="text-sm text-muted">{t('ops.noOperations')}</p>}</div>}</Panel>{(browserStatus.value.status?.running||browserStatus.value.screenshot)&&<><div className="mt-6"><Subheading title={t('ops.browser')} extra={<span className="text-ui-micro font-bold uppercase tracking-widest text-muted">{browserStatus.value.status?.running?t('ops.browser.running'):t('ops.browser.idle')}</span>}/></div>
<Panel className="min-w-0 p-5">
 <div className="flex flex-wrap items-center gap-3 text-ui-tiny text-muted">
  <StatusPill status={browserStatus.value.status?.available?'available':'unavailable'}>{browserStatus.value.status?.available?t('ops.browser.available'):t('ops.browser.unavailable')}</StatusPill>
  <span className="min-w-0 flex-1">{t('ops.browser.desc')}</span>
  <Action variant="secondary" onClick={()=>{browserStatus.reload();setShotTick(value=>value+1)}}><RefreshCw size={14}/> {t('ops.refresh')}</Action>
 </div>
 {browserStatus.value.screenshot?<figure className="mt-3"><figcaption className="text-ui-micro font-bold uppercase tracking-widest text-muted">{t('ops.browser.latest')}</figcaption><img key={shotTick} src={'/api/browser/screenshot?v='+shotTick} alt={t('ops.browser.latest')} className="mt-2 max-h-[360px] w-full rounded-lg border border-divider-soft bg-surface-soft object-contain"/></figure>:<p className="mt-3 text-ui-tiny text-muted">{t('ops.browser.empty')}</p>}
</Panel>
</>}<div className="mt-6"><Subheading title={t('ops.events')} extra={<span className="text-ui-micro font-bold uppercase tracking-widest text-muted">{t('ui.label.recentActivity')}</span>}/></div><Panel className="min-w-0 p-5">{audit.value.length?audit.value.map(a=>{const Icon=iconFor(a.event);return <div className="flex min-w-0 items-start gap-3 border-b border-divider-soft py-3 last:border-0" key={a.id}><span className="grid size-9 shrink-0 place-items-center rounded-lg bg-surface-warm text-muted"><Icon size={16}/></span><div className="min-w-0 flex-1"><strong>{auditEventLabel(a.event)}</strong></div><time>{formatDateTime(a.created_at||a.createdAt)}</time></div>}):<Empty icon={Activity} title={t('ops.noEvents')} description={t('ops.noEvents.desc')}/>}</Panel></>}
 {section==='settings'&&<>
  <div className="mb-4 flex min-h-10 flex-nowrap items-center"><h2 className="m-0 text-ui-subtitle font-bold tracking-tight text-ink">{t('ops.settings.title')}</h2></div>
  <div className="flex min-w-0 flex-col gap-4 md:flex-row">
   <nav aria-label={t('ops.settings.title')} className="flex shrink-0 flex-nowrap gap-1 overflow-x-auto whitespace-nowrap md:w-36 md:flex-col md:overflow-visible">
    <Button key="general" variant="bare" type="button" aria-current={settingsTab==='general'?'page':undefined} onClick={()=>setSettingsTab('general')} className={'inline-flex min-h-9 shrink-0 items-center rounded-lg px-3 py-2 text-left text-ui-xs '+(settingsTab==='general'?'bg-brand-subtle font-[650] text-brand-hover':'text-muted hover:bg-divider-soft')}>{loc==='en'?'General':'일반'}</Button>
    <Button key="remote" variant="bare" type="button" aria-current={settingsTab==='remote'?'page':undefined} onClick={()=>setSettingsTab('remote')} className={'inline-flex min-h-9 shrink-0 items-center rounded-lg px-3 py-2 text-left text-ui-xs '+(settingsTab==='remote'?'bg-brand-subtle font-[650] text-brand-hover':'text-muted hover:bg-divider-soft')}>{loc==='en'?'Remote':'원격'}</Button>
    <Button key="backup" variant="bare" type="button" aria-current={settingsTab==='backup'?'page':undefined} onClick={()=>setSettingsTab('backup')} className={'inline-flex min-h-9 shrink-0 items-center rounded-lg px-3 py-2 text-left text-ui-xs '+(settingsTab==='backup'?'bg-brand-subtle font-[650] text-brand-hover':'text-muted hover:bg-divider-soft')}>{loc==='en'?'Backup':'백업'}</Button>
    <Button key="system" variant="bare" type="button" aria-current={settingsTab==='system'?'page':undefined} onClick={()=>setSettingsTab('system')} className={'inline-flex min-h-9 shrink-0 items-center rounded-lg px-3 py-2 text-left text-ui-xs '+(settingsTab==='system'?'bg-brand-subtle font-[650] text-brand-hover':'text-muted hover:bg-divider-soft')}>{loc==='en'?'System':'시스템'}</Button>
    <Button key="advanced" variant="bare" type="button" aria-current={settingsTab==='advanced'?'page':undefined} onClick={()=>setSettingsTab('advanced')} className={'inline-flex min-h-9 shrink-0 items-center rounded-lg px-3 py-2 text-left text-ui-xs '+(settingsTab==='advanced'?'bg-brand-subtle font-[650] text-brand-hover':'text-muted hover:bg-divider-soft')}>{loc==='en'?'Advanced':'고급'}</Button>
    <div className="my-2 border-t border-divider-soft" aria-hidden="true"/>
    {([['home','nav.home'],['agents','nav.agents'],['models','nav.models'],['operations','nav.operations']] as const).map(([id,label])=><Button key={id} variant="bare" type="button" onClick={()=>{window.location.hash='#/'+id}} className="shrink-0 rounded-lg px-3 py-2 text-left text-ui-tiny text-muted hover:bg-divider-soft">{t(label)}</Button>)}
   </nav>
   <div className="grid min-w-0 flex-1 content-start gap-4 [&>section]:!mt-0">
    {settingsTab==='general'&&<><Panel className="min-w-0 p-5"><Subheading title={t('ops.language')} extra={<span className="text-ui-tiny text-muted">{t('ops.settings.languageName')}</span>}/><p>{t('ops.language.desc')}</p><SelectInput value={loc} onChange={e=>setLocale(e.target.value as 'ko'|'en')}><option value="ko">한국어</option><option value="en">English</option></SelectInput></Panel><Panel className="min-w-0 p-5"><Subheading title={t('ops.perm.title')} extra={<Shield size={19}/>}/>
 <p className="mb-3 text-ui-xs text-muted">{t('ops.perm.desc')}</p>
 <div className="divide-y divide-divider-soft" role="radiogroup" aria-label={t('ops.perm.title')}>
 {([
  ['plan',t('chat.perm.plan.label'),t('chat.perm.plan.detail')],
  ['request',t('chat.perm.request.label'),t('chat.perm.request.detail')],
  ['workspace',t('chat.perm.workspace.label'),t('chat.perm.workspace.detail')],
  ['auto',t('chat.perm.auto.label'),t('chat.perm.auto.detail')],
  ['full',t('chat.perm.full.label'),t('chat.perm.full.detail')],
 ] as const).map(([mode,label,desc])=><label key={mode} className={'flex cursor-pointer items-start gap-3 px-1 py-2.5 '+(permMode===mode?'font-[650]':'hover:bg-surface-soft')}>
  <input type="radio" name="perm-mode" className="mt-0.5" checked={permMode===mode}
   disabled={policySaving||policy.loading||Boolean(policy.error)} onChange={()=>setPermMode(mode)}/>
  <span className="min-w-0"><strong className="block text-ui-xs">{label}</strong>
  <small className="mt-0.5 block text-ui-tiny text-muted">{desc}</small></span></label>)}
 </div>
 <details className="mt-4">
  <summary className="cursor-pointer text-ui-tiny text-muted">{t('ops.perm.killSummary')}</summary>
  <label className="mt-2 flex cursor-pointer items-start gap-3 rounded-xl border border-divider-soft p-3">
   <input type="checkbox" className="mt-0.5" checked={Boolean(policy.value.killSwitch)}
    disabled={policySaving||policy.loading||Boolean(policy.error)}
    onChange={e=>void savePolicy({...policy.value,killSwitch:e.target.checked})}/>
   <span className="min-w-0"><strong className="block text-ui-xs">{t('ops.perm.killTitle')}</strong>
   <small className="mt-0.5 block text-ui-tiny text-muted">{t('ops.perm.killDesc')}</small></span>
  </label>
 </details></Panel></>}
    
    {settingsTab==='remote'&&<><Panel className="min-w-0 p-5"><Subheading title={t('ops.gateway')} extra={<Lock size={19}/>}/><p>{t('ops.gateway.desc')}</p><FormField label={t('ops.adminToken')}><TextInput type="password"  value={token} onChange={e=>setToken(e.target.value)}/></FormField><Action variant="secondary" onClick={()=>{setAuthToken(token);setMessage(t('ops.tokenApplied'))}}><KeyRound size={16}/> {t('ops.applyToken')}</Action><RelayPanel/></Panel><Suspense fallback={null}><RemoteWorkPanel/></Suspense></>}
    {settingsTab==='backup'&&<Suspense fallback={null}><BackupPanel/></Suspense>}
    {settingsTab==='system'&&<><Suspense fallback={null}><QuarantinePanel/><SessionProfilesPanel/><SearchConnectPanel/></Suspense>
     <FoldedPanel label={loc==='en'?'Updates':'업데이트'}><Suspense fallback={null}><AppUpdatePanel/></Suspense></FoldedPanel>
     <FoldedPanel label={loc==='en'?'Health check':'상태 점검'}><DoctorPanel/></FoldedPanel>
     <FoldedPanel label={loc==='en'?'Computer control':'컴퓨터 조작'}><AccessibilityPanel/></FoldedPanel>
     <FoldedPanel label={loc==='en'?'Install':'설치'}><InstallPanel/></FoldedPanel>
     <FoldedPanel label={loc==='en'?'Verification record':'검증 기록'}><GoldenPanel/></FoldedPanel>
    </>}
    {settingsTab==='advanced'&&<><FoldedPanel label={loc==='en'?'Built-in features':'내장 기능'}><Suspense fallback={null}><ExtensionRuntimeControls/></Suspense></FoldedPanel><FoldedPanel label={loc==='en'?'Developer connection':'개발자 연결'}><Suspense fallback={null}><SdkIntegrationPanel/></Suspense></FoldedPanel><FoldedPanel label={loc==='en'?'Instructions':'지시문'}><Suspense fallback={null}><HarnessPromptsPanel/></Suspense></FoldedPanel><FoldedPanel label={loc==='en'?'Learning settings':'학습 설정'}><Suspense fallback={null}><AlgorithmManager/></Suspense></FoldedPanel></>}
   </div>
  </div>
 </>}
 {(error||policy.error)&&<Notice message={error||policy.error}/>}
 {message&&<div className="my-3 flex items-center gap-2 rounded-xl border border-status-success/30 bg-status-success-surface p-3 text-sm text-status-success"><Check size={16}/>{message}</div>}
 
 </div>
}
function JobList({jobs,onChanged}:{jobs:any[];onChanged:()=>void}){
 return <div className="flex min-w-0 flex-col gap-3">
  {jobs.slice(0,30).map(job=><JobWorkflowCard key={job.id} job={job} onChanged={onChanged}/>)}
  {!jobs.length&&<Panel><Empty icon={Workflow} title={t('ops.noJobs')} description={t('ops.noJobs.desc')}/></Panel>}
 </div>
}

// Loop35: rare system panels fold behind a specific label and mount only
// when opened, so the system tab opens quiet and fetches nothing extra.
function FoldedPanel({label,children}:{label:string;children:React.ReactNode}){
 const [open,setOpen]=useState(false)
 return <details className="rounded-xl border border-divider-soft bg-white" onToggle={e=>setOpen((e.target as HTMLDetailsElement).open)}>
  <summary className="cursor-pointer px-5 py-3.5 text-ui-xs font-[650]">{label}</summary>
  {open&&<div className="px-1 pb-1 [&>section]:!mt-0">{children}</div>}
 </details>
}
