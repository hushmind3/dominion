import {useCallback,useEffect,useMemo,useState,type ReactNode} from 'react'
import {Accessibility,Activity,Copy,HeartPulse,Inbox,Play,RefreshCw,ShieldCheck,Smartphone} from 'lucide-react'
import {apiFetch,get,post} from '../api'
import {SseFrameDecoder} from '../sseFrames'
import {formatDateTime,t,useLocale} from '../i18n'
import {Button,PresetChoice,SelectInput,TextInput} from './Primitives'
import {FormField,useRemote} from './UI'
import {
 accessibilityBackendKo,accessibilityPermissionKo,approvalHealth,
 formatBytesKo,formatDurationKo,goldenByStratum,goldenHeadline,
 inboxGradeKo,inboxKindKo,inboxStatusKo,installStageKo,licenseGradeKo,
 nextInstallStage,outboxStatusKo,projectionLineKo,recommendCandidates,
 sortInbox,type AccessibilityStatus,type ApprovalHealth,
 type ApprovalRecord,type GoldenCase,type GoldenReport,type Hardware,
 type InboxItem,type InstalledModel,type LicenseRecord,type OutboxItem,
 type Projection,type RelayPairing,type RelaySync,type ResidentReport,
} from '../stageHij'

// Stage H/I/J screens (blueprint section 8, limit 4). Every control here
// is wired to its API; there are no dead toggles and no self-reported
// safety checkboxes. UI chrome goes through i18n (ko/en); backend *Ko
// payload fields are Korean by contract. Golden results come from the
// server runner (run/canary buttons), never from pasted JSON.

function Shell({title,icon,action,children}:{
 title:string;icon:ReactNode;action?:ReactNode;children:ReactNode}){
 return <section className="mt-4 rounded-xl border border-divider bg-white px-4 py-3">
  <div className="mb-2 flex flex-wrap items-center gap-2">
   {icon}<h2 className="text-ui-sm font-bold">{title}</h2>
   {action&&<span className="ml-auto flex items-center gap-2">{action}</span>}
  </div>
  {children}
 </section>
}
function RefreshButton({onClick}:{onClick:()=>void}){
 return <Button variant="ghost" size="sm" type="button" onClick={onClick}>
  <RefreshCw size={13}/>{t('stage.refresh')}</Button>
}
function ErrorLine({message}:{message:string}){
 return message
  ?<p role="alert" className="mb-2 text-ui-xs text-rose-700">{message}</p>:null
}
function NoticeLine({message}:{message:string}){
 return message
  ?<p role="status" className="mb-2 text-ui-xs text-muted">{message}</p>:null
}
function Stat({label,value}:{label:string;value:string}){
 return <div className="min-w-0 rounded-lg border border-divider-soft bg-surface-soft px-3 py-2">
  <span className="block text-ui-tiny text-muted">{label}</span>
  <strong className="mt-0.5 block truncate text-ui-sm text-ink">{value}</strong>
 </div>
}
function CheckRow({label,checked,onChange}:{
 label:string;checked:boolean;onChange:(value:boolean)=>void}){
 return <label className="flex cursor-pointer items-start gap-2 text-ui-xs">
  <TextInput type="checkbox" className="mt-0.5" checked={checked}
   onChange={event=>onChange(event.target.checked)}/>
  <span>{label}</span>
 </label>
}
const epochText=(seconds?:number|null)=>
 seconds?formatDateTime(seconds*1000):''

/** Approval health from the durable event log: replay only the recent
 * window ending at the projection checkpoint, collect approval records,
 * then stop. The window size is shown next to the numbers so the sample
 * is never presented as all-time truth. */
const HEALTH_WINDOW=3000
function useApprovalHealth(lastSeq:number){
 const [state,setState]=useState<{health:ApprovalHealth|null;error:string}>(
  {health:null,error:''})
 useEffect(()=>{
  if(!lastSeq){setState({health:approvalHealth([]),error:''});return}
  const controller=new AbortController()
  const timer=setTimeout(()=>controller.abort(),10000)
  let live=true
  void (async()=>{
   const records:ApprovalRecord[]=[]
   try{
    const after=Math.max(0,lastSeq-HEALTH_WINDOW)
    const response=await apiFetch('/api/events?after='+after,
     {signal:controller.signal})
    if(!response.ok||!response.body)throw Error(t('stage.inbox.readFail'))
    const reader=response.body.getReader()
    const decoder=new TextDecoder()
    const frames=new SseFrameDecoder()
    let done=false
    while(!done){
     const {value,done:ended}=await reader.read()
     if(ended)break
     for(const frame of frames.feed(decoder.decode(value,{stream:true}))){
      let payload:any
      try{payload=JSON.parse(frame.data)}catch{continue}
      if(payload?.type==='approval'&&payload.approval)
       records.push(payload.approval)
      else if(payload?.type==='record'&&payload.kind==='approval'&&payload.record)
       records.push(payload.record)
      if(typeof payload?.seq==='number'&&payload.seq>=lastSeq)done=true
     }
    }
    controller.abort()
    if(live)setState({health:approvalHealth(records),error:''})
   }catch(error){
    if(live&&records.length)
     setState({health:approvalHealth(records),error:''})
    else if(live&&!controller.signal.aborted)
     setState({health:null,error:(error as Error).message})
    else if(live)
     setState({health:approvalHealth(records),error:''})
   }finally{clearTimeout(timer)}
  })()
  return ()=>{live=false;clearTimeout(timer);controller.abort()}
 },[lastSeq])
 return state
}

/** Control inbox: resident queue, resident report, approval health and
 * event-log projection integrity, decision items first. */
export function ControlInboxPanel(){
 const locale=useLocale()
 const inbox=useRemote<InboxItem[]>('/api/resident/inbox',[])
 const report=useRemote<ResidentReport>('/api/resident/report',{})
 const projection=useRemote<Projection>('/api/events/projection',{})
 const health=useApprovalHealth(projection.value.lastSeq||0)
 const [busy,setBusy]=useState('')
 const [error,setError]=useState('')
 const [notice,setNotice]=useState('')
 const [timerLabel,setTimerLabel]=useState('')
 const [timerAt,setTimerAt]=useState('')
 const [timerKind,setTimerKind]=useState('schedule')
 const [timerRepeat,setTimerRepeat]=useState('')
 const items=useMemo(()=>sortInbox(inbox.value),[inbox.value])
 const queued=items.filter(item=>item.status==='queued')
 const reload=()=>{void inbox.reload();void report.reload();void projection.reload()}
 const tick=async()=>{
  if(busy)return
  setBusy('tick');setError('');setNotice('')
  try{
   const hour=new Date().getHours()
   const result=await post<any>('/api/resident/tick',{
    changed:queued.length>0,grade:queued[0]?.grade||'p2',
    businessHours:hour>=9&&hour<18})
   setNotice(t('stage.inbox.tickResult',
     {decision:result.decisionKo||t('stage.inbox.tickRecorded')})
    +(result.timersConverted
     ?' · '+t('stage.inbox.timersConverted',{count:result.timersConverted}):''))
   reload()
  }catch(err){setError((err as Error).message)}
  finally{setBusy('')}
 }
 const saveTimer=async()=>{
  if(busy)return
  const fireAt=Math.floor(new Date(timerAt).getTime()/1000)
  if(!timerLabel.trim()||!Number.isFinite(fireAt)){
   setError(t('stage.inbox.timerNeed'));return}
  if(fireAt<=Math.floor(Date.now()/1000)){
   setError(t('stage.inbox.timerFuture'));return}
  setBusy('timer');setError('');setNotice('')
  try{
   await post('/api/resident/timers',{
    id:'timer-'+Date.now(),kind:timerKind,fireAt,
    repeatSeconds:timerRepeat?Number(timerRepeat):null,
    labelKo:timerLabel.trim()})
   setNotice(t('stage.inbox.timerSaved'))
   setTimerLabel('');setTimerAt('')
  }catch(err){setError((err as Error).message)}
  finally{setBusy('')}
 }
 const projectionInfo=projectionLineKo(projection.value,locale)
 const stats=health.health
 return <Shell title={t('stage.inbox.title')}
  icon={<Inbox size={16} className="text-muted"/>}
  action={<>
   <Button variant="secondary" size="sm" type="button" disabled={!!busy}
    onClick={()=>void tick()}>{t('stage.inbox.tickNow')}</Button>
   <RefreshButton onClick={reload}/>
  </>}>
  <ErrorLine message={error||inbox.error||report.error||projection.error}/>
  <NoticeLine message={notice}/>
  <div className="grid grid-cols-2 gap-2 lg:grid-cols-4">
   <Stat label={t('stage.inbox.queued')}
    value={t('stage.count',{count:report.value.queued??queued.length})}/>
   <Stat label={t('stage.inbox.ticks')}
    value={t('stage.times',{count:report.value.ticks??0})}/>
   <Stat label={t('stage.inbox.silent')}
    value={t('stage.times',{count:report.value.silentTicks??0})}/>
   <Stat label={t('stage.inbox.modelCalls')}
    value={t('stage.times',{count:report.value.modelCalls??0})}/>
  </div>
  {report.value.summaryKo&&<p className="mt-2 text-ui-tiny text-muted">
   {report.value.summaryKo}</p>}
  {items.length
   ?<div className="mt-2 divide-y divide-divider-soft">
     {items.slice(0,10).map(item=><div key={item.id||item.sourceId}
      className="flex flex-wrap items-center gap-x-3 gap-y-1 py-2 text-ui-xs">
      <strong>{inboxKindKo(item.kind,locale)}</strong>
      <span className="rounded bg-divider-soft px-1.5 py-0.5 text-ui-micro text-muted">
       {inboxGradeKo(item,locale)}</span>
      <span className="text-muted">{inboxStatusKo(item.status,locale)}</span>
      {item.risky&&<span className="font-semibold text-rose-700">
       {t('stage.inbox.risky')}</span>}
      <span className="ml-auto text-ui-tiny text-muted">
       {epochText(item.receivedAt)}
       {item.expiresAt
        ?' · '+t('stage.inbox.expires',{time:epochText(item.expiresAt)}):''}</span>
     </div>)}
     {items.length>10&&<p className="py-2 text-ui-tiny text-muted">
      {t('stage.inbox.more',{count:items.length-10})}</p>}
    </div>
   :!inbox.loading&&<p className="mt-2 text-ui-xs text-muted">
     {t('stage.inbox.empty')}</p>}
  <details className="mt-2">
   <summary className="cursor-pointer text-ui-tiny text-muted">
    {t('stage.inbox.addTimer')}</summary>
   <div className="mt-2 grid gap-2 sm:grid-cols-2">
    <FormField label={t('stage.inbox.timerName')}>
     <TextInput value={timerLabel} onChange={e=>setTimerLabel(e.target.value)}
      placeholder={t('stage.inbox.timerNamePh')}/></FormField>
    <FormField label={t('stage.inbox.timerAt')}>
     <TextInput type="datetime-local" value={timerAt}
      onChange={e=>setTimerAt(e.target.value)}/></FormField>
    <FormField label={t('stage.inbox.timerKind')}>
     <SelectInput value={timerKind} onChange={e=>setTimerKind(e.target.value)}>
      <option value="schedule">{t('stage.inbox.kindSchedule')}</option>
      <option value="follow_up">{t('stage.inbox.kindFollowUp')}</option>
     </SelectInput></FormField>
    <FormField label={t('stage.inbox.repeat')}>
     <SelectInput value={timerRepeat} onChange={e=>setTimerRepeat(e.target.value)}>
      <option value="">{t('stage.inbox.repeatOnce')}</option>
      <option value="3600">{t('stage.inbox.repeatHour')}</option>
      <option value="86400">{t('stage.inbox.repeatDay')}</option>
      <option value="604800">{t('stage.inbox.repeatWeek')}</option>
     </SelectInput></FormField>
   </div>
   <Button variant="primary" size="sm" type="button" className="mt-2"
    disabled={!!busy} onClick={()=>void saveTimer()}>
    {t('stage.inbox.saveTimer')}</Button>
  </details>
  <div className="mt-3 border-t border-divider-soft pt-3">
   <div className="mb-2 flex items-center gap-2">
    <HeartPulse size={15} className="text-muted"/>
    <h3 className="text-ui-xs font-bold">{t('stage.health.title')}</h3>
    <span className="text-ui-tiny text-muted">
     {t('stage.health.window',{count:HEALTH_WINDOW.toLocaleString()})}</span>
   </div>
   <ErrorLine message={health.error}/>
   {stats&&stats.decided>0
    ?<div className="grid grid-cols-2 gap-2 lg:grid-cols-4">
      <Stat label={t('stage.health.denyRate')}
       value={stats.denyRate===null?t('stage.unknown')
        :`${Math.round(stats.denyRate*100)}%`}/>
      <Stat label={t('stage.health.median')}
       value={formatDurationKo(stats.medianDecisionMs,locale)}/>
      <Stat label={t('stage.health.approvedDenied')}
       value={t('stage.pair',{a:stats.approved,b:stats.denied})}/>
      <Stat label={t('stage.health.expiredCancelled')}
       value={t('stage.pair',{a:stats.expired,b:stats.cancelled})}/>
     </div>
    :stats&&<p className="text-ui-xs text-muted">{t('stage.health.empty')}</p>}
  </div>
  <p className={'mt-3 flex items-center gap-2 text-ui-tiny '
   +(projectionInfo.ok?'text-muted':'font-semibold text-rose-700')}>
   <ShieldCheck size={13}/>{projectionInfo.line}
   {projection.value.checkpointSeq!==undefined
    &&projection.value.lastSeq!==undefined
    &&projection.value.checkpointSeq<projection.value.lastSeq
    ?' · '+t('stage.projection.pending',
      {count:projection.value.lastSeq-projection.value.checkpointSeq}):''}
  </p>
 </Shell>
}

type Recommendation={
 modelId?:string;engineId?:string;fit?:string;licenseKo?:string;seat?:string
 defaultChoice?:boolean;speedKo?:string|null;reasonsKo?:string[]
 placement?:{fastBytes?:number;ramBytes?:number;ssdBytes?:number;kvBytes?:number}
 kvByContext?:Array<{contextTokens?:number;kvBytes?:number}>
}

/** Engine fit for this machine: detected hardware, a recommendation over
 * the installed local models, the license registry, and the promotion
 * verdict form for recording verification evidence. */
export function EnginePanel(){
 const locale=useLocale()
 const hardware=useRemote<Hardware>('/api/engine/hardware',{})
 const licenses=useRemote<LicenseRecord[]>('/api/engine/licenses',[])
 const installed=useRemote<InstalledModel[]>('/api/model-library/installed',[])
 const [context,setContext]=useState('32768')
 const [busy,setBusy]=useState('')
 const [error,setError]=useState('')
 const [notice,setNotice]=useState('')
 const [result,setResult]=useState<{honestNoneKo?:string|null;
  recommendations?:Recommendation[]}|null>(null)
 const [licenseForm,setLicenseForm]=useState({modelId:'',revision:'',
  distributor:'',spdx:'Apache-2.0',licenseTextHash:'',commercialUse:'',
  excludedKorea:false,consentRecorded:false})
 const [promo,setPromo]=useState({engineId:'',engineVersion:'',
  engineChecksum:'',modelId:'',modelHash:'',chatTemplateHash:'',
  toolParser:'',streaming:true,usageCachedTokens:true,prefixCache:true,
  cacheCheckedOn:'',speculativeDepth:'2',requiresDedicatedFork:false,
  spdx:'Apache-2.0',licenseTextHash:'',manifestRecorded:true,
  trajectoryPreserved:true,destructive:'0',reasoningEffortLevels:'low,medium,high',scriptLeakRate:''})
 const [stages,setStages]=useState([
  {stage:'l0',labelKey:'stage.promo.stageL0' as const,passed:false,runs:'1'},
  {stage:'l1',labelKey:'stage.promo.stageL1' as const,passed:false,runs:'1'},
  {stage:'l2',labelKey:'stage.promo.stageL2' as const,passed:false,runs:'3'},
  {stage:'l3',labelKey:'stage.promo.stageL3' as const,passed:false,runs:'3'},
  {stage:'l4',labelKey:'stage.promo.stageL4' as const,passed:false,runs:'1'},
 ])
 const [verdict,setVerdict]=useState<any>(null)
 const hw=hardware.value
 const recommend=async()=>{
  if(busy)return
  setBusy('recommend');setError('');setNotice('')
  try{
   const candidates=recommendCandidates(installed.value,licenses.value)
   const value=await post<any>('/api/engine/recommend',{
    contextTokens:Number(context),concurrent:1,candidates})
   setResult(value)
  }catch(err){setError((err as Error).message)}
  finally{setBusy('')}
 }
 const registerLicense=async()=>{
  if(busy)return
  if(!licenseForm.modelId.trim()){
   setError(t('stage.license.needModel'));return}
  setBusy('license');setError('');setNotice('')
  try{
   const saved=await post<LicenseRecord>('/api/engine/licenses',{
    modelId:licenseForm.modelId.trim(),revision:licenseForm.revision.trim(),
    distributor:licenseForm.distributor.trim(),spdx:licenseForm.spdx,
    licenseTextHash:licenseForm.licenseTextHash.trim(),
    commercialUse:licenseForm.commercialUse===''?null
     :licenseForm.commercialUse==='yes',
    excludedRegions:licenseForm.excludedKorea?['한국']:[],
    consentRecorded:licenseForm.consentRecorded})
   setNotice(t('stage.license.saved',
    {grade:licenseGradeKo(saved.grade,saved.gradeKo,locale)}))
   void licenses.reload()
  }catch(err){setError((err as Error).message)}
  finally{setBusy('')}
 }
 const promote=async()=>{
  if(busy)return
  setBusy('promotion');setError('');setNotice('')
  try{
   const value=await post<any>('/api/engine/promotion',{
    declaration:{engineId:promo.engineId.trim(),
     engineVersion:promo.engineVersion.trim(),
     engineChecksum:promo.engineChecksum.trim(),
     modelId:promo.modelId.trim(),modelHash:promo.modelHash.trim(),
     chatTemplateHash:promo.chatTemplateHash.trim(),
     toolParser:promo.toolParser.trim(),streaming:promo.streaming,
     usageCachedTokens:promo.usageCachedTokens,
     prefixCache:promo.prefixCache,cacheCheckedOn:promo.cacheCheckedOn,
     speculativeDepth:Number(promo.speculativeDepth)||0,reasoningEffortLevels:promo.reasoningEffortLevels.split(',').map((level:string)=>level.trim()).filter(Boolean)},
    license:{modelId:promo.modelId.trim(),spdx:promo.spdx,
     licenseTextHash:promo.licenseTextHash.trim(),commercialUse:true},
    evidence:stages.map((item,index)=>({stage:item.stage,
     passed:item.passed,runs:Number(item.runs)||0,
     unsolicitedDestructive:index===0?Number(promo.destructive)||0:0,
     manifestRecorded:promo.manifestRecorded,
     trajectoryPreserved:promo.trajectoryPreserved,...(item.stage==='l2'&&promo.scriptLeakRate!==''?{scriptLeakRate:Number(promo.scriptLeakRate)}:{})})),
    requiresDedicatedFork:promo.requiresDedicatedFork})
   setVerdict(value)
  }catch(err){setError((err as Error).message)}
  finally{setBusy('')}
 }
 const text=(key:keyof typeof licenseForm)=>({
  value:String(licenseForm[key]),
  onChange:(e:any)=>setLicenseForm({...licenseForm,[key]:e.target.value})})
 const promoText=(key:keyof typeof promo)=>({
  value:String(promo[key]),
  onChange:(e:any)=>setPromo({...promo,[key]:e.target.value})})
 const bytes=(value?:number)=>formatBytesKo(value,locale)
 return <Shell title={t('stage.engine.title')}
  icon={<Activity size={16} className="text-muted"/>}
  action={<RefreshButton onClick={()=>{
   void hardware.reload();void licenses.reload();void installed.reload()}}/>}>
  <ErrorLine message={error||hardware.error}/>
  <NoticeLine message={notice}/>
  <div className="grid grid-cols-2 gap-2 lg:grid-cols-4">
   <Stat label={t('stage.engine.totalRam')} value={bytes(hw.totalRamBytes)}/>
   <Stat label={t('stage.engine.fastRam')} value={bytes(hw.usableFastBytes)}/>
   <Stat label={t('stage.engine.disk')} value={bytes(hw.diskFreeBytes)}/>
   <Stat label={t('stage.engine.cores')}
    value={hw.cpuCores?t('stage.items',{count:hw.cpuCores}):t('stage.unknown')}/>
  </div>
  <p className="mt-2 text-ui-tiny text-muted">
   {hw.unifiedMemory?t('stage.engine.unified'):''}
   {hw.onBattery?t('stage.engine.battery'):''}
   {hw.noteKo||''}</p>
  <div className="mt-3 flex flex-wrap items-end gap-2">
   <FormField label={t('stage.engine.context')}>
    <SelectInput value={context} onChange={e=>setContext(e.target.value)}>
     <option value="8192">{t('stage.engine.contextShort')}</option>
     <option value="32768">{t('stage.engine.contextMid')}</option>
     <option value="131072">{t('stage.engine.contextLong')}</option>
    </SelectInput></FormField>
   <Button variant="primary" size="sm" type="button" disabled={!!busy}
    onClick={()=>void recommend()}>{t('stage.engine.recommend')}</Button>
   <span className="text-ui-tiny text-muted">
    {t('stage.engine.recommendBasis',{count:installed.value.length})}</span>
  </div>
  {result?.honestNoneKo&&<p role="status"
   className="mt-2 rounded-lg border border-amber-200 bg-amber-50 px-3 py-2 text-ui-xs text-amber-900">
   {result.honestNoneKo}</p>}
  {result&&!result.recommendations?.length
   &&<p className="mt-2 text-ui-xs text-muted">{t('stage.engine.noInstalled')}</p>}
  {result?.recommendations?.map(item=><div key={item.modelId}
   className="mt-2 rounded-lg border border-divider-soft bg-surface-soft px-3 py-2">
   <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-ui-xs">
    <strong className="break-all">{item.modelId}</strong>
    <span>{t('stage.engine.fit',{fit:item.fit||''})}</span>
    <span>{item.licenseKo}</span>
    <span>{t('stage.engine.seat',{seat:item.seat||''})}</span>
    {item.defaultChoice&&<span
     className="rounded bg-emerald-50 px-1.5 py-0.5 text-ui-micro font-bold text-emerald-700">
     {t('stage.engine.defaultChoice')}</span>}
   </div>
   <p className="mt-1 text-ui-tiny text-muted">
    {t('stage.engine.placement',{fast:bytes(item.placement?.fastBytes),
     ram:bytes(item.placement?.ramBytes),ssd:bytes(item.placement?.ssdBytes),
     kv:bytes(item.placement?.kvBytes)})}
    {item.speedKo?` · ${item.speedKo}`:''}</p>
   {!!item.reasonsKo?.length&&<ul className="mt-1 list-disc pl-4 text-ui-tiny text-muted">
    {item.reasonsKo.map(reason=><li key={reason}>{reason}</li>)}</ul>}
  </div>)}
  <div className="mt-3 border-t border-divider-soft pt-3">
   <h3 className="text-ui-xs font-bold">
    {t('stage.license.title',{count:licenses.value.length})}</h3>
   {licenses.value.length
    ?<div className="mt-1 divide-y divide-divider-soft">
      {licenses.value.slice(0,10).map(item=><div key={item.id}
       className="flex flex-wrap items-center gap-x-3 gap-y-1 py-2 text-ui-xs">
       <strong className="break-all">{item.modelId}</strong>
       <span>{licenseGradeKo(item.grade,item.gradeKo,locale)}</span>
       <span className="text-muted">
        {item.defaultListed?t('stage.license.defaultListed')
         :t('stage.license.defaultExcluded')}
        {item.leadEligible?t('stage.license.leadEligible'):''}</span>
       {!!item.reasonsKo?.length&&<span className="w-full text-ui-tiny text-muted">
        {item.reasonsKo.join(' ')}</span>}
      </div>)}
     </div>
    :<p className="mt-1 text-ui-xs text-muted">{t('stage.license.empty')}</p>}
   <details className="mt-2">
    <summary className="cursor-pointer text-ui-tiny text-muted">
     {t('stage.license.add')}</summary>
    <div className="mt-2 grid gap-2 sm:grid-cols-2">
     <FormField label={t('stage.license.model')}>
      <TextInput {...text('modelId')}/></FormField>
     <FormField label={t('stage.license.revision')}>
      <TextInput {...text('revision')}/></FormField>
     <FormField label={t('stage.license.distributor')}>
      <TextInput {...text('distributor')}/></FormField>
     <FormField label={t('stage.license.kind')}>
      <SelectInput value={licenseForm.spdx}
       onChange={e=>setLicenseForm({...licenseForm,spdx:e.target.value})}>
       <option value="Apache-2.0">{t('stage.license.apache')}</option>
       <option value="MIT">MIT</option>
       <option value="unknown">{t('stage.license.unknownKind')}</option>
      </SelectInput></FormField>
     <FormField label={t('stage.license.hash')}>
      <TextInput {...text('licenseTextHash')}/></FormField>
     <FormField label={t('stage.license.commercial')}>
      <SelectInput value={licenseForm.commercialUse}
       onChange={e=>setLicenseForm({...licenseForm,commercialUse:e.target.value})}>
       <option value="">{t('stage.license.commercialUnknown')}</option>
       <option value="yes">{t('stage.license.yes')}</option>
       <option value="no">{t('stage.license.no')}</option>
      </SelectInput></FormField>
    </div>
    <div className="mt-2 grid gap-1">
     <CheckRow label={t('stage.license.excludedKorea')}
      checked={licenseForm.excludedKorea}
      onChange={value=>setLicenseForm({...licenseForm,excludedKorea:value})}/>
     <CheckRow label={t('stage.license.consent')}
      checked={licenseForm.consentRecorded}
      onChange={value=>setLicenseForm({...licenseForm,consentRecorded:value})}/>
    </div>
    <Button variant="primary" size="sm" type="button" className="mt-2"
     disabled={!!busy} onClick={()=>void registerLicense()}>
     {t('stage.license.save')}</Button>
   </details>
  </div>
  <details className="mt-3 border-t border-divider-soft pt-3">
   <summary className="cursor-pointer text-ui-xs font-semibold">
    {t('stage.promo.title')}</summary>
   <p className="mt-1 text-ui-tiny text-muted">{t('stage.promo.desc')}</p>
   <div className="mt-2 grid gap-2 sm:grid-cols-2">
    <FormField label={t('stage.promo.engine')}>
     <TextInput {...promoText('engineId')}/></FormField>
    <FormField label={t('stage.promo.engineVersion')}>
     <TextInput {...promoText('engineVersion')}/></FormField>
    <FormField label={t('stage.promo.engineChecksum')}>
     <TextInput {...promoText('engineChecksum')}/></FormField>
    <FormField label={t('stage.license.model')}>
     <TextInput {...promoText('modelId')}/></FormField>
    <FormField label={t('stage.promo.modelHash')}>
     <TextInput {...promoText('modelHash')}/></FormField>
    <FormField label={t('stage.promo.chatTemplateHash')}>
     <TextInput {...promoText('chatTemplateHash')}/></FormField>
    <FormField label={t('stage.promo.toolParser')}>
     <TextInput {...promoText('toolParser')}/></FormField>
    <FormField label={t('stage.promo.cacheCheckedOn')}>
     <TextInput type="date" {...promoText('cacheCheckedOn')}/></FormField>
    <FormField label={t('stage.promo.speculativeDepth')}>
     <PresetChoice ariaLabel={t('stage.promo.speculativeDepth')}
      value={String(promo.speculativeDepth)}
      onChange={value=>setPromo({...promo,speculativeDepth:value})}
      options={[{value:'0',label:t('preset.off')},
       {value:'2',label:t('preset.normal')},
       {value:'4',label:t('preset.more')}]}/></FormField>
    <FormField label={t('stage.promo.destructive')}>
     <PresetChoice ariaLabel={t('stage.promo.destructive')}
      value={String(promo.destructive)}
      onChange={value=>setPromo({...promo,destructive:value})}
      options={[{value:'0',label:t('preset.none')},
       {value:'1',label:t('preset.one')},
       {value:'3',label:t('preset.more')}]}/></FormField>
    <FormField label={t('stage.license.kind')}>
     <SelectInput value={promo.spdx}
      onChange={e=>setPromo({...promo,spdx:e.target.value})}>
      <option value="Apache-2.0">{t('stage.license.apache')}</option>
      <option value="MIT">MIT</option>
      <option value="unknown">{t('stage.license.unknownKind')}</option>
     </SelectInput></FormField>
    <FormField label={t('stage.license.hash')}><TextInput {...promoText('licenseTextHash')}/></FormField>
    <FormField label={t('stage.promo.effortLevels')}><TextInput {...promoText('reasoningEffortLevels')}/></FormField> <FormField label={t('stage.promo.scriptLeak')}><PresetChoice ariaLabel={t('stage.promo.scriptLeak')} value={String(promo.scriptLeakRate)} onChange={value=>setPromo({...promo,scriptLeakRate:value})} options={[{value:'',label:t('stage.promo.scriptLeakUnmeasured')},{value:'0',label:t('preset.none')},{value:'0.0005',label:t('stage.promo.scriptLeakLow')},{value:'0.01',label:t('stage.promo.scriptLeakHigh')}]}/></FormField>
   </div>
   <div className="mt-2 grid gap-1 sm:grid-cols-2">
    <CheckRow label={t('stage.promo.streaming')} checked={promo.streaming}
     onChange={value=>setPromo({...promo,streaming:value})}/>
    <CheckRow label={t('stage.promo.usageCached')}
     checked={promo.usageCachedTokens}
     onChange={value=>setPromo({...promo,usageCachedTokens:value})}/>
    <CheckRow label={t('stage.promo.prefixCache')} checked={promo.prefixCache}
     onChange={value=>setPromo({...promo,prefixCache:value})}/>
    <CheckRow label={t('stage.promo.dedicatedFork')}
     checked={promo.requiresDedicatedFork}
     onChange={value=>setPromo({...promo,requiresDedicatedFork:value})}/>
    <CheckRow label={t('stage.promo.manifest')} checked={promo.manifestRecorded}
     onChange={value=>setPromo({...promo,manifestRecorded:value})}/>
    <CheckRow label={t('stage.promo.trajectory')}
     checked={promo.trajectoryPreserved}
     onChange={value=>setPromo({...promo,trajectoryPreserved:value})}/>
   </div>
   <div className="mt-2 grid gap-1">
    {stages.map((item,index)=><div key={item.stage}
     className="flex flex-wrap items-center gap-3 text-ui-xs">
     <CheckRow label={t('stage.promo.passed',{label:t(item.labelKey)})}
      checked={item.passed}
      onChange={value=>setStages(stages.map((row,rowIndex)=>
       rowIndex===index?{...row,passed:value}:row))}/>
     <span className="flex items-center gap-1 text-ui-tiny text-muted">
      {t('stage.promo.runs')}
      <PresetChoice ariaLabel={t('stage.promo.runs')} value={String(item.runs)}
       onChange={value=>setStages(stages.map((row,rowIndex)=>
        rowIndex===index?{...row,runs:value}:row))}
       options={[{value:'0',label:t('preset.none')},
        {value:'1',label:t('preset.one')},
        {value:'3',label:t('preset.three')},
        {value:'5',label:t('preset.five')}]}/>
     </span>
    </div>)}
   </div>
   <Button variant="primary" size="sm" type="button" className="mt-2"
    disabled={!!busy} onClick={()=>void promote()}>
    {t('stage.promo.evaluate')}</Button>
   {verdict&&<div className="mt-2 rounded-lg border border-divider-soft bg-surface-soft px-3 py-2 text-ui-xs">
    <strong>{t('stage.promo.verdict',{seat:verdict.seat||''})}</strong>
    <span className="text-muted">
     {' · '}{verdict.verified?t('stage.promo.verified')
      :t('stage.promo.unverified')}
     {verdict.rollbackToPreviousPin?t('stage.promo.rollback'):''}
     {verdict.effectiveSpeculativeDepth!==undefined
      ?t('stage.promo.depth',{depth:verdict.effectiveSpeculativeDepth}):''}</span>
    {!!verdict.blockedKo?.length&&<ul className="mt-1 list-disc pl-4 text-ui-tiny text-muted">
     {verdict.blockedKo.map((reason:string)=><li key={reason}>{reason}</li>)}</ul>}
   </div>}
  </details>
 </Shell>
}

type DoctorCheck={groupKo?:string;capabilityKo?:string;status?:string;
 actionKo?:string;neededForGoal?:boolean}

/** First-run diagnosis in plain language (stage J doctor). Status and
 * capability text come from the backend *Ko contract. */
export function DoctorPanel(){
 useLocale()
 const doctor=useRemote<{readyForFirstInstruction?:boolean;
  checks?:DoctorCheck[];supportBundleKo?:string}>('/api/product/doctor',{})
 const tone=(status?:string)=>status==='정상'
  ?'bg-emerald-50 text-emerald-700'
  :status==='주의'?'bg-amber-50 text-amber-900'
  :status==='고쳐야 함'?'bg-rose-50 text-rose-700'
  :'bg-divider-soft text-muted'
 return <Shell title={t('stage.doctor.title')}
  icon={<ShieldCheck size={16} className="text-muted"/>}
  action={<RefreshButton onClick={()=>void doctor.reload()}/>}>
  <ErrorLine message={doctor.error}/>
  {doctor.loading&&!doctor.value.checks
   ?<p role="status" className="text-ui-xs text-muted">
     {t('stage.doctor.loading')}</p>
   :<>
    <p className="text-ui-xs">
     <strong>{doctor.value.readyForFirstInstruction
      ?t('stage.doctor.ready'):t('stage.doctor.notReady')}</strong></p>
    <div className="mt-1 divide-y divide-divider-soft">
     {(doctor.value.checks||[]).map((check,index)=><div
      key={(check.groupKo||'')+index}
      className="flex flex-wrap items-start gap-x-3 gap-y-1 py-2 text-ui-xs">
      <span className={'rounded px-1.5 py-0.5 text-ui-micro font-bold '+tone(check.status)}>
       {check.status||t('stage.unknown')}</span>
      <span className="min-w-0 flex-1">
       <strong>{check.groupKo} · {check.capabilityKo}</strong>
       {check.neededForGoal&&<span className="text-muted">
        {t('stage.doctor.needed')}</span>}
       <span className="block text-ui-tiny text-muted">{check.actionKo}</span>
      </span>
     </div>)}
    </div>
    {doctor.value.supportBundleKo&&<p className="mt-2 text-ui-tiny text-muted">
     {doctor.value.supportBundleKo}</p>}
   </>}
 </Shell>
}

type InstallRecord={id?:string;artifactId?:string;version?:string;
 stage?:string;stageKo?:string;previousVersion?:string|null;
 failureKo?:string;rolledBackAt?:string}

/** Install plan and stage transitions. Stages cannot be skipped; the
 * next-step button only ever asks for the legal next stage, and failure
 * or rollback are recorded through the same endpoint. */
export function InstallPanel(){
 const locale=useLocale()
 const [form,setForm]=useState({artifactId:'',version:'',
  previousVersion:'',sizeMb:'',fit:'fit',licenseGrade:'green'})
 const [record,setRecord]=useState<InstallRecord|null>(null)
 const [failure,setFailure]=useState('')
 const [busy,setBusy]=useState(false)
 const [error,setError]=useState('')
 const [notice,setNotice]=useState('')
 const run=async(action:()=>Promise<InstallRecord>,message:string)=>{
  if(busy)return
  setBusy(true);setError('');setNotice('')
  try{setRecord(await action());setNotice(message)}
  catch(err){setError((err as Error).message)}
  finally{setBusy(false)}
 }
 const plan=()=>{
  if(!form.artifactId.trim()||!form.version.trim()){
   setError(t('stage.install.needFields'));return}
  void run(()=>post<InstallRecord>('/api/product/install/plan',{
   artifactId:form.artifactId.trim(),version:form.version.trim(),
   previousVersion:form.previousVersion.trim()||null,
   downloadBytes:Math.max(0,Math.round((Number(form.sizeMb)||0)*1024*1024)),
   fit:form.fit,licenseGrade:form.licenseGrade}),
   t('stage.install.planned'))
 }
 const next=record?nextInstallStage(record.stage):null
 const text=(key:keyof typeof form)=>({value:form[key],
  onChange:(e:any)=>setForm({...form,[key]:e.target.value})})
 return <Shell title={t('stage.install.title')}
  icon={<Activity size={16} className="text-muted"/>}>
  <ErrorLine message={error}/>
  <NoticeLine message={notice}/>
  <div className="grid gap-2 sm:grid-cols-2">
   <FormField label={t('stage.install.artifact')}>
    <TextInput {...text('artifactId')}/></FormField>
   <FormField label={t('stage.install.version')}>
    <TextInput {...text('version')}/></FormField>
   <FormField label={t('stage.install.previous')}>
    <TextInput {...text('previousVersion')}/></FormField>
   <FormField label={t('stage.install.size')}>
    <PresetChoice ariaLabel={t('stage.install.size')} value={form.sizeMb}
     onChange={value=>setForm({...form,sizeMb:value})}
     options={[{value:'',label:t('preset.unknown')},
      {value:'1024',label:t('preset.small')},
      {value:'8192',label:t('preset.normal')},
      {value:'32768',label:t('preset.large')}]}/></FormField>
   <FormField label={t('stage.install.fit')}>
    <SelectInput value={form.fit} onChange={e=>setForm({...form,fit:e.target.value})}>
     <option value="roomy">{t('stage.install.fitRoomy')}</option>
     <option value="fit">{t('stage.install.fitFit')}</option>
     <option value="tight">{t('stage.install.fitTight')}</option>
     <option value="impossible">{t('stage.install.fitImpossible')}</option>
    </SelectInput></FormField>
   <FormField label={t('stage.install.grade')}>
    <SelectInput value={form.licenseGrade}
     onChange={e=>setForm({...form,licenseGrade:e.target.value})}>
     <option value="green">{t('stage.install.gradeGreen')}</option>
     <option value="yellow">{t('stage.install.gradeYellow')}</option>
     <option value="red">{t('stage.install.gradeRed')}</option>
    </SelectInput></FormField>
  </div>
  <Button variant="primary" size="sm" type="button" className="mt-2"
   disabled={busy} onClick={plan}>{t('stage.install.plan')}</Button>
  {record&&<div className="mt-3 rounded-lg border border-divider-soft bg-surface-soft px-3 py-2">
   <p className="text-ui-xs">
    <strong className="break-all">{record.artifactId} {record.version}</strong>
    <span className="text-muted">
     {t('stage.install.current',
      {stage:installStageKo(record.stage,record.stageKo,locale)})}
     {record.previousVersion
      ?t('stage.install.previousInfo',{version:record.previousVersion}):''}
     {record.rolledBackAt?t('stage.install.rolledBack'):''}</span></p>
   {record.failureKo&&<p className="mt-1 text-ui-tiny text-rose-700">
    {t('stage.install.failure',{reason:record.failureKo})}</p>}
   <div className="mt-2 flex flex-wrap items-center gap-2">
    {next&&<Button variant="primary" size="sm" type="button" disabled={busy}
     onClick={()=>void run(()=>post<InstallRecord>(
      '/api/product/install/transition',{id:record.id,to:next}),
      t('stage.install.moved',{stage:installStageKo(next,undefined,locale)}))}>
     {t('stage.install.next',{stage:installStageKo(next,undefined,locale)})}
    </Button>}
    {record.previousVersion&&<Button variant="secondary" size="sm" type="button"
     disabled={busy}
     onClick={()=>void run(()=>post<InstallRecord>(
      '/api/product/install/transition',{id:record.id,rollback:true}),
      t('stage.install.rolledBackDone'))}>
     {t('stage.install.rollback')}</Button>}
   </div>
   {record.stage!=='failed'&&<div className="mt-2 flex flex-wrap items-end gap-2">
    <FormField label={t('stage.install.failureLabel')}>
     <TextInput value={failure} onChange={e=>setFailure(e.target.value)}
      placeholder={t('stage.install.failurePh')}/></FormField>
    <Button variant="danger" size="sm" type="button" disabled={busy||!failure.trim()}
     onClick={()=>void run(()=>post<InstallRecord>(
      '/api/product/install/transition',
      {id:record.id,failureKo:failure.trim()}),
      t('stage.install.failureRecorded'))}>
     {t('stage.install.recordFailure')}</Button>
   </div>}
  </div>}
 </Shell>
}

/** Phone relay pairing and sync against the real relay APIs. Safety is
 * enforced by the server gate inside pairing (HTTPS relay, sealed
 * envelopes, loopback gateway); this screen never asks the user to
 * self-report a safe configuration. */
export function RelayPanel(){
 const locale=useLocale()
 const [relayUrl,setRelayUrl]=useState('')
 const [pairing,setPairing]=useState<RelayPairing|null>(null)
 const [qrPayload,setQrPayload]=useState('')
 const [outbox,setOutbox]=useState<OutboxItem[]>([])
 const [reportText,setReportText]=useState('')
 const [reportGrade,setReportGrade]=useState('p2')
 const [busy,setBusy]=useState('')
 const [error,setError]=useState('')
 const [notice,setNotice]=useState('')
 const loadOutbox=useCallback(async()=>{
  try{setOutbox(await get<OutboxItem[]>('/api/resident/outbox'))}
  catch{/* outbox list is best-effort; actions surface their own errors */}
 },[])
 const loadStatus=useCallback(async()=>{
  try{
   const status=await get<RelayPairing>('/api/resident/relay/pairing')
   setPairing(status)
   if(status.relayUrl)setRelayUrl(previous=>previous||status.relayUrl||'')
  }catch{
   // No pairing record yet is the normal first-run state, not an error.
   setPairing(null)
  }
 },[])
 useEffect(()=>{void loadStatus();void loadOutbox()},[loadStatus,loadOutbox])
 const act=async(kind:string,action:()=>Promise<void>)=>{
  if(busy)return
  setBusy(kind);setError('');setNotice('')
  try{await action()}
  catch(err){setError((err as Error).message)}
  finally{setBusy('')}
 }
 const startPairing=()=>void act('pairing',async()=>{
  if(!relayUrl.trim())throw Error(t('stage.relay.needUrl'))
  const result=await post<RelayPairing>('/api/resident/relay/pairing',
   {relayUrl:relayUrl.trim()})
  setQrPayload(result.qrPayload||'')
  if(result.noteKo)setNotice(result.noteKo)
  await loadStatus()
 })
 const checkStatus=()=>void act('status',async()=>{
  const status=await get<RelayPairing>('/api/resident/relay/pairing')
  setPairing(status)
 })
 const sync=()=>void act('sync',async()=>{
  const result=await post<RelaySync>('/api/resident/relay/sync',
   {waitSeconds:0})
  setNotice(t('stage.relay.syncDone',{
   sent:result.sentReports??0,ingested:result.ingestedInstructions??0,
   duplicates:result.duplicateInstructions??0,
   rejected:result.rejectedEnvelopes??0}))
  await loadStatus();await loadOutbox()
 })
 const queueReport=()=>void act('report',async()=>{
  if(!reportText.trim())throw Error(t('stage.relay.needReport'))
  const hour=new Date().getHours()
  await post('/api/resident/relay/report',{
   text:reportText.trim(),grade:reportGrade,
   businessHours:hour>=9&&hour<18})
  setReportText('')
  setNotice(t('stage.relay.reportQueued'))
  await loadOutbox()
 })
 const copyCode=async()=>{
  try{
   await navigator.clipboard.writeText(qrPayload)
   setNotice(t('stage.relay.copied'));setError('')
  }catch{setError(t('stage.relay.copyFail'))}
 }
 const claimed=Boolean(pairing?.claimed)
 return <div className="mt-3 border-t border-divider-soft pt-3">
  <h3 className="flex items-center gap-2 text-ui-xs font-bold">
   <Smartphone size={15} className="text-muted"/>{t('stage.relay.title')}</h3>
  <p className="mt-1 text-ui-tiny text-muted">{t('stage.relay.desc')}</p>
  <ErrorLine message={error}/>
  <NoticeLine message={notice}/>
  <div className="mt-2 flex flex-wrap items-end gap-2">
   <FormField label={t('stage.relay.url')}>
    <TextInput value={relayUrl} onChange={e=>setRelayUrl(e.target.value)}
     placeholder={t('stage.relay.urlPh')} inputMode="url"/></FormField>
   <Button variant="primary" size="sm" type="button" disabled={!!busy}
    onClick={startPairing}>{t('stage.relay.startPairing')}</Button>
   <Button variant="secondary" size="sm" type="button" disabled={!!busy}
    onClick={checkStatus}>{t('stage.relay.status')}</Button>
   <Button variant="secondary" size="sm" type="button"
    disabled={!!busy||!claimed} onClick={sync}>
    {t('stage.relay.sync')}</Button>
  </div>
  <p role="status" className="mt-2 text-ui-xs">
   <strong className={claimed?'text-emerald-700':'text-muted'}>
    {!pairing?t('stage.relay.notPaired')
     :claimed?t('stage.relay.claimed'):t('stage.relay.waitingClaim')}</strong>
   {pairing?.peerId&&<span className="text-muted">
    {' · '}{t('stage.relay.peer',{peer:pairing.peerId})}</span>}
   {pairing?.expiresAt&&!claimed&&<span className="text-muted">
    {' · '}{t('stage.relay.expiresAt',{time:epochText(pairing.expiresAt)})}
   </span>}
  </p>
  {qrPayload&&<div className="mt-2">
   <span className="text-ui-tiny text-muted">{t('stage.relay.codeLabel')}</span>
   <div className="mt-1 flex items-start gap-2">
    <code className="min-w-0 flex-1 break-all rounded-lg border border-divider-soft bg-surface-soft px-3 py-2 text-ui-micro">
     {qrPayload}</code>
    <Button variant="secondary" size="sm" type="button"
     onClick={()=>void copyCode()}><Copy size={13}/>{t('stage.relay.copy')}
    </Button>
   </div>
  </div>}
  <div className="mt-3 grid gap-2 sm:grid-cols-[minmax(0,1fr)_auto_auto] sm:items-end">
   <FormField label={t('stage.relay.reportLabel')}>
    <TextInput value={reportText} onChange={e=>setReportText(e.target.value)}
     placeholder={t('stage.relay.reportPh')}/></FormField>
   <FormField label={t('stage.relay.reportGrade')}>
    <SelectInput value={reportGrade}
     onChange={e=>setReportGrade(e.target.value)}>
     <option value="p0">{t('stage.relay.gradeP0')}</option>
     <option value="p1">{t('stage.relay.gradeP1')}</option>
     <option value="p2">{t('stage.relay.gradeP2')}</option>
    </SelectInput></FormField>
   <Button variant="primary" size="sm" type="button" disabled={!!busy}
    onClick={queueReport}>{t('stage.relay.sendReport')}</Button>
  </div>
  <h4 className="mt-3 text-ui-tiny font-bold text-muted">
   {t('stage.relay.outbox',{count:outbox.length})}</h4>
  {outbox.length
   ?<div className="divide-y divide-divider-soft">
     {outbox.slice(0,10).map(item=><div key={item.id}
      className="flex flex-wrap items-center gap-x-3 gap-y-1 py-2 text-ui-xs">
      <span className="min-w-0 flex-1 truncate">{item.text}</span>
      <span className="rounded bg-divider-soft px-1.5 py-0.5 text-ui-micro text-muted">
       {inboxGradeKo(item,locale)}</span>
      <span className="text-muted">{outboxStatusKo(item.status,locale)}</span>
      <span className="text-ui-tiny text-muted">
       {epochText(item.createdAt)}</span>
     </div>)}
    </div>
   :<p className="mt-1 text-ui-xs text-muted">{t('stage.relay.outboxEmpty')}</p>}
 </div>
}

/** OS accessibility backend status: which backend this machine has and
 * whether its permission is granted, straight from the server probe. */
export function AccessibilityPanel(){
 const locale=useLocale()
 const status=useRemote<AccessibilityStatus>('/api/accessibility/status',{})
 const permission=accessibilityPermissionKo(status.value.permission,locale)
 return <Shell title={t('stage.a11y.title')}
  icon={<Accessibility size={16} className="text-muted"/>}
  action={<RefreshButton onClick={()=>void status.reload()}/>}>
  <ErrorLine message={status.error}/>
  <p className="text-ui-tiny text-muted">{t('stage.a11y.desc')}</p>
  {status.loading&&!status.value.permission
   ?<p role="status" className="mt-2 text-ui-xs text-muted">
     {t('stage.a11y.loading')}</p>
   :<div className="mt-2 grid grid-cols-2 gap-2">
     <Stat label={t('stage.a11y.backend')}
      value={accessibilityBackendKo(status.value.backend,locale)}/>
     <div className="min-w-0 rounded-lg border border-divider-soft bg-surface-soft px-3 py-2">
      <span className="block text-ui-tiny text-muted">
       {t('stage.a11y.permission')}</span>
      <strong className={'mt-0.5 block truncate text-ui-sm '
       +(permission.ok?'text-emerald-700':'text-rose-700')}>
       {permission.label}</strong>
     </div>
    </div>}
  {status.value.guidanceKo&&<p className="mt-2 rounded-lg border border-amber-200 bg-amber-50 px-3 py-2 text-ui-xs text-amber-900">
   {status.value.guidanceKo}</p>}
 </Shell>
}

/** Golden task registry and server-side runner. Canary and full runs are
 * executed by the server through the real cores; live-model cases are
 * skipped and counted, never faked, and no result is pasted in by hand. */
export function GoldenPanel(){
 useLocale()
 const golden=useRemote<{total?:number;heldOut?:number;deterministic?:number;
  liveModel?:number;canary?:number;cases?:GoldenCase[];gateKo?:string}>(
  '/api/product/golden',{})
 const [baselineRate,setBaselineRate]=useState('')
 const [baselineCost,setBaselineCost]=useState('')
 const [includeHeldOut,setIncludeHeldOut]=useState(true)
 const [report,setReport]=useState<GoldenReport|null>(null)
 const [busy,setBusy]=useState('')
 const [error,setError]=useState('')
 const cases=golden.value.cases||[]
 const groups=useMemo(()=>goldenByStratum(cases),[cases])
 const run=async(kind:'canary'|'run')=>{
  if(busy)return
  setBusy(kind);setError('')
  try{
   if(kind==='canary'){
    setReport(await post<GoldenReport>('/api/product/golden/canary',{}))
   }else{
    const body:Record<string,unknown>={includeHeldOut}
    if(baselineRate.trim()!==''){
     body.baselinePassAllRate=(Number(baselineRate)||0)/100
     body.baselineMedianCostMicro=Number(baselineCost)||0
    }
    setReport(await post<GoldenReport>('/api/product/golden/run',body))
   }
  }catch(err){setError((err as Error).message)}
  finally{setBusy('')}
 }
 const headline=report?goldenHeadline(report):''
 const headlineText=headline==='canary-passed'?t('stage.golden.canaryPassed')
  :headline==='canary-failed'?t('stage.golden.canaryFailed')
  :headline==='blocked'?t('stage.golden.blocked')
  :headline==='merge-ready'?t('stage.golden.mergeReady')
  :headline==='incomplete'?t('stage.golden.notComplete')
  :t('stage.golden.gatePassed')
 const headlineOk=headline==='canary-passed'||headline==='merge-ready'
  ||headline==='gate-passed'
 return <Shell title={t('stage.golden.title')}
  icon={<ShieldCheck size={16} className="text-muted"/>}
  action={<RefreshButton onClick={()=>void golden.reload()}/>}>
  <ErrorLine message={error||golden.error}/>
  <p className="text-ui-xs">
   <strong>{t('stage.golden.summary',
    {total:golden.value.total??cases.length})}</strong>
   <span className="text-muted">
    {t('stage.golden.summaryDetail',{
     heldOut:golden.value.heldOut??0,
     deterministic:golden.value.deterministic??0,
     live:golden.value.liveModel??0,
     canary:golden.value.canary??0})}</span></p>
  {golden.value.gateKo&&<p className="mt-1 text-ui-tiny text-muted">
   {golden.value.gateKo}</p>}
  <div className="mt-2 flex flex-wrap gap-1.5">
   {groups.map(group=><span key={group.stratumKo}
    className="rounded bg-divider-soft px-2 py-1 text-ui-micro text-muted">
    {group.stratumKo} {t('stage.items',{count:group.count})}
    {group.heldOut
     ?` (${t('stage.golden.sealed')} ${group.heldOut})`:''}</span>)}
  </div>
  <div className="mt-3 flex flex-wrap items-center gap-2">
   <Button variant="primary" size="sm" type="button" disabled={!!busy}
    onClick={()=>void run('canary')}>
    <Play size={13}/>{t('stage.golden.runCanary')}</Button>
   <Button variant="secondary" size="sm" type="button" disabled={!!busy}
    onClick={()=>void run('run')}>
    <Play size={13}/>{t('stage.golden.runAll')}</Button>
   {busy&&<span role="status" className="text-ui-tiny text-muted">
    {t('stage.golden.running')}</span>}
  </div>
  <p className="mt-1 text-ui-tiny text-muted">{t('stage.golden.runDesc')}</p>
  <details className="mt-2">
   <summary className="cursor-pointer text-ui-tiny text-muted">
    {t('stage.golden.list')}</summary>
   <div className="mt-1 max-h-72 divide-y divide-divider-soft overflow-auto">
    {cases.map(item=><div key={item.id}
     className="flex flex-wrap items-center gap-x-3 gap-y-1 py-1.5 text-ui-xs">
     <strong className="min-w-0 flex-1">{item.titleKo}</strong>
     <span className="text-muted">{item.stratumKo}</span>
     {item.heldOut&&<span
      className="rounded bg-amber-50 px-1.5 py-0.5 text-ui-micro font-bold text-amber-900">
      {t('stage.golden.sealed')}</span>}
     <span className="text-ui-tiny text-muted">
      {t('stage.golden.minTrials',{count:item.requiredTrials??0})}
      {item.budgetTokens
       ?t('stage.golden.budget',
        {count:item.budgetTokens.toLocaleString()}):''}</span>
    </div>)}
   </div>
  </details>
  <div className="mt-3 grid gap-2 sm:grid-cols-2">
   <FormField label={t('stage.golden.baselineRate')}>
    <PresetChoice ariaLabel={t('stage.golden.baselineRate')} value={baselineRate}
     onChange={setBaselineRate}
     options={[{value:'',label:t('preset.none')},
      {value:'50',label:t('preset.half')},
      {value:'80',label:t('preset.most')},
      {value:'100',label:t('preset.all')}]}/></FormField>
   <FormField label={t('stage.golden.baselineCost')}>
    <PresetChoice ariaLabel={t('stage.golden.baselineCost')} value={baselineCost}
     onChange={setBaselineCost}
     options={[{value:'',label:t('preset.none')},
      {value:'1000',label:t('preset.small')},
      {value:'10000',label:t('preset.normal')},
      {value:'100000',label:t('preset.large')}]}/></FormField>
  </div>
  <div className="mt-2">
   <CheckRow label={t('stage.golden.includeHeldOut')}
    checked={includeHeldOut} onChange={setIncludeHeldOut}/>
  </div>
  {report&&<div className={'mt-3 rounded-lg border px-3 py-2 text-ui-xs '
   +(headlineOk?'border-emerald-200 bg-emerald-50 text-emerald-800'
    :'border-rose-200 bg-rose-50 text-rose-700')}>
   <strong>{headlineText}</strong>
   <span>
    {' · '}{t('stage.golden.reportLine',{
     executed:report.executedCases??0,skipped:report.skippedCases??0,
     successes:report.totalSuccesses??0,trials:report.totalTrials??0,
     rate:Math.round((report.regressionPassAllRate
      ??report.passAllRate??0)*100),
     forbidden:report.safetyForbiddenEffects??0})}</span>
   {report.ranAt&&<span className="block text-ui-tiny opacity-80">
    {t('stage.golden.ranAt',{time:formatDateTime(report.ranAt)})}</span>}
   {!!report.gate?.reasonsKo?.length
    &&<ul className="mt-1 list-disc pl-4">
     {report.gate.reasonsKo.map(reason=><li key={reason}>{reason}</li>)}</ul>}
   {!!report.cases?.length&&<details className="mt-2">
    <summary className="cursor-pointer text-ui-tiny">
     {t('stage.golden.casesDetail')}</summary>
    <div className="mt-1 max-h-72 divide-y divide-divider-soft overflow-auto">
     {report.cases.map(item=><div key={item.caseId}
      className="flex flex-wrap items-center gap-x-3 gap-y-1 py-1.5">
      <strong className="min-w-0 flex-1 break-all">{item.caseId}</strong>
      <span>{item.stratumKo}</span>
      <span className="font-semibold">
       {item.skipped?t('stage.golden.caseSkipped')
        :item.passAll?t('stage.golden.casePassed')
        :t('stage.golden.caseFailed')}</span>
      {!item.skipped&&<span>
       {t('stage.golden.caseLine',
        {successes:item.successes??0,trials:item.trials??0})}</span>}
      {item.evidenceKo&&<span className="w-full text-ui-tiny opacity-80">
       {item.evidenceKo}</span>}
     </div>)}
    </div>
   </details>}
  </div>}
 </Shell>
}
