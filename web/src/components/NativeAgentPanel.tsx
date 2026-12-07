import {useEffect,useState} from 'react'
import {Play,RefreshCw,Square,Sparkles} from 'lucide-react'
import {get,post,type Provider} from '../api'
import {ModelPicker} from './ModelPicker'
import {StatusPill} from './StatusPill'
import {useProviderModels} from '../hooks/useProviderModels'
import {piWorkspace} from '../pi-web'
import {refresh} from './UI'
import {useLocale} from '../i18n'
import {piJobRunning,piJobSession,type PiProductJob} from '../features/piJobs'

export function NativeAgentPanel({providers}:{providers:Provider[]}){
 const en=useLocale()==='en'
 const [instruction,setInstruction]=useState('')
 const [providerId,setProviderId]=useState('')
 const [model,setModel]=useState('')
 const [verifyCommand,setVerifyCommand]=useState('')
 const [toolsEnabled,setToolsEnabled]=useState(true)
 const [run,setRun]=useState<PiProductJob|null>(null)
 const [busy,setBusy]=useState(false)
 const [error,setError]=useState('')
 const catalogue=useProviderModels(providerId)

 useEffect(()=>{
  let alive=true
  void get<PiProductJob[]>('/api/jobs').then(rows=>{
   if(alive)setRun(rows.find(job=>job.kind==='prompt')||null)
  }).catch(e=>{if(alive)setError((e as Error).message)})
  return()=>{alive=false}
 },[])
 useEffect(()=>{
  if(!run?.id||!piJobRunning(run))return
  let alive=true
  const poll=()=>void get<PiProductJob>('/api/jobs/'+encodeURIComponent(run.id)).then(next=>{
   if(alive){setRun(next);refresh('/api/jobs')}
  }).catch(e=>{if(alive)setError((e as Error).message)})
  const timer=setInterval(poll,2000)
  return()=>{alive=false;clearInterval(timer)}
 },[run?.id,run?.status])

 const start=async()=>{
  if(busy||!instruction.trim()||providerId&&!model||verifyCommand.trim()&&!toolsEnabled)return
  setBusy(true);setError('')
  try{
   const workspaceDir=await piWorkspace()
   const created=await post<PiProductJob>('/api/jobs',{kind:'prompt',input:{
    prompt:instruction.trim(),workspaceDir,toolsEnabled,
    ...(providerId?{providerId,model}:{}),
    ...(verifyCommand.trim()?{verifyCommand:verifyCommand.trim()}:{}),
   }})
   setRun(created);setInstruction('');refresh('/api/jobs')
  }catch(e){setError((e as Error).message)}
  finally{setBusy(false)}
 }
 const cancel=async()=>{
  if(!run||!piJobRunning(run)||busy)return
  setBusy(true);setError('')
  try{
   setRun(await post<PiProductJob>('/api/jobs/'+encodeURIComponent(run.id)+'/cancel',{}))
   refresh('/api/jobs')
  }catch(e){setError((e as Error).message)}
  finally{setBusy(false)}
 }
 const session=run?piJobSession(run):undefined
 return <section className="mt-4 rounded-xl border border-divider bg-white">
  <div className="flex items-center gap-2 border-b border-[#F0EAE1] px-4 py-3">
   <Sparkles size={17} className="text-[#AF5B3A]"/>
   <div><h2 className="text-[13px] font-bold">{en?'Autonomous work':'자동 작업'}</h2>
    <p className="mt-0.5 text-[11px] text-ink-soft">{en?'Runs in a real native Pi session. Completion is not a claim of independent verification.':'순정 Pi 세션에서 실제 작업을 실행합니다. 독립 검증 여부는 별도로 표시합니다.'}</p>
   </div>
  </div>
  <div className="grid gap-3 p-4">
   <label className="text-[12px] font-semibold" htmlFor="sdk-goal">{en?'What would you like done?':'무엇을 해드릴까요?'}</label>
   <textarea id="sdk-goal" value={instruction} onChange={e=>setInstruction(e.target.value)} rows={3} maxLength={64000}
    className="w-full resize-y rounded-xl border border-divider bg-[#FCFBF9] p-3 text-[12px] outline-none focus:border-[#A36A4A]"/>
   <div className="flex flex-wrap items-end gap-3">
    <label className="flex min-w-44 flex-1 flex-col gap-1 text-[11px] text-[#746A5F]">
     {en?'Provider':'모델 제공자'}
     <select value={providerId} onChange={e=>{setProviderId(e.target.value);setModel('')}}
      className="h-9 rounded-lg border border-divider bg-white px-3 text-[12px]">
      <option value="">{en?'Pi default model':'Pi 기본 모델'}</option>
      {providers.filter(p=>p.enabled).map(p=><option key={p.id} value={p.id}>{p.name}</option>)}
     </select>
    </label>
    {providerId&&<div className="flex min-w-44 flex-1 flex-col gap-1 text-[11px] text-[#746A5F]">
     <span>{en?'Model':'모델'}</span>
     <ModelPicker providerId={providerId} value={model} onChange={setModel} catalogue={catalogue} ariaLabel={en?'Select Pi model':'Pi 모델 선택'}/>
    </div>}
    <button type="button" onClick={()=>void start()} disabled={busy||!instruction.trim()||Boolean(providerId&&!model)||Boolean(verifyCommand.trim()&&!toolsEnabled)}
     className="flex h-9 items-center gap-2 rounded-lg bg-[#AE5337] px-4 text-[12px] font-semibold text-white disabled:opacity-40">
     <Play size={14}/>{busy?(en?'Working…':'처리 중…'):(en?'Start Pi task':'Pi 작업 실행')}
    </button>
   </div>
   <label className="flex items-center gap-2 text-[11px] text-[#746A5F]">
    <input type="checkbox" checked={toolsEnabled} onChange={e=>setToolsEnabled(e.target.checked)}/>
    {en?'Allow Pi tools for this run':'이 작업에 Pi 도구 사용 허용'}
   </label>
   <details className="text-[11px] text-[#746A5F]">
    <summary className="cursor-pointer select-none">{en?'Optional: verify the executed command':'선택 사항: 실제 Pi 명령 실행 기록 검증'}</summary>
    <input aria-label={en?'Verification command':'검증 명령'} value={verifyCommand} onChange={e=>setVerifyCommand(e.target.value)} maxLength={2048}
     placeholder="npm test" className="mt-2 h-9 w-full rounded-lg border border-divider px-3 text-[12px]"/>
    <p className="mt-1">{en?'Verification checks recorded Pi tool execution. No separate command is run.':'Pi가 실행한 도구 기록으로 검증하며, 검증기가 명령을 별도로 실행하지 않습니다.'}</p>
   </details>
   {error&&<p role="alert" className="rounded-lg bg-[#FFF3EE] p-3 text-[11px] text-[#A54027]">{error}</p>}
   {run&&<div className="rounded-xl border border-divider bg-[#FCFBF9] p-3">
    <div className="flex flex-wrap items-center justify-between gap-2">
     <StatusPill status={run.status}/>
     <span className="text-[11px] text-[#82796D]">
      {typeof run.result?.tokens==='number'?run.result.tokens.toLocaleString()+' tokens':''}
     </span>
    </div>
    <p className="mt-2 break-words text-[11px] text-[#766F67]">{run.input?.prompt||''}</p>
    {run.result?.text&&<div className="mt-3 whitespace-pre-wrap break-words border-t border-divider pt-3 text-[12px]">{run.result.text}</div>}
    {run.result?.taskOutcome&&<p className="mt-2 text-[11px] text-[#766F67]">
     {run.result.taskOutcome==='succeeded'?(en?'Specified criteria passed':'지정된 완료 조건 충족'):
      run.result.taskOutcome==='failed'?(en?'Criteria failed':'완료 조건 미충족'):(en?'No independent acceptance evidence':'독립 검증 근거 없음')}
    </p>}
    {run.error&&<p role="alert" className="mt-2 text-[11px] text-[#A54027]">{run.error}</p>}
    <div className="mt-3 flex flex-wrap gap-2">
     {piJobRunning(run)&&<button type="button" disabled={busy} onClick={()=>void cancel()} className="flex items-center gap-1 rounded-lg border border-divider px-3 py-2 text-[11px]">
      <Square size={13}/>{en?'Stop':'중단'}
     </button>}
     {session&&<a href={'#/chat?session='+encodeURIComponent(session)} className="inline-flex items-center gap-1 rounded-lg border border-divider px-3 py-2 text-[11px]">
      <RefreshCw size={13}/>{en?'Inspect native Pi session':'실제 Pi 세션 확인'}
     </a>}
    </div>
    {run.status==='needs_review'&&<p role="alert" className="mt-2 text-[11px] text-amber-700">
     {en?'Execution is uncertain; inspect the native session before retrying.':'실행 상태가 불명확합니다. 원본 Pi 세션을 확인한 뒤 재시도하세요.'}
    </p>}
   </div>}
  </div>
 </section>
}
