import {useEffect,useMemo,useState,type ReactNode} from 'react'
import {Activity,HeartPulse,Inbox,RefreshCw,ShieldCheck} from 'lucide-react'
import {apiFetch,post} from '../api'
import {SseFrameDecoder} from '../sseFrames'
import {formatDateTime} from '../i18n'
import {Button,SelectInput,TextArea,TextInput} from './Primitives'
import {FormField,useRemote} from './UI'
import {
 approvalHealth,formatBytesKo,formatDurationKo,goldenByStratum,
 inboxGradeKo,inboxKindKo,inboxStatusKo,installStageKo,licenseGradeKo,
 nextInstallStage,parseGoldenRuns,projectionLineKo,recommendCandidates,
 sortInbox,type ApprovalHealth,type ApprovalRecord,type GoldenCase,
 type Hardware,type InboxItem,type InstalledModel,type LicenseRecord,
 type Projection,type ResidentReport,
} from '../stageHij'

// Stage H/I/J screens (blueprint section 8, limit 4). Every control here
// is wired to its API; there are no dead toggles. Visible text is Korean
// only and backend status values pass through the translation helpers in
// stageHij.ts before rendering.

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
function RefreshButton({onClick,label='새로고침'}:{onClick:()=>void;label?:string}){
 return <Button variant="ghost" size="sm" type="button" onClick={onClick}>
  <RefreshCw size={13}/>{label}</Button>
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
const epochKo=(seconds?:number|null)=>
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
    if(!response.ok||!response.body)throw Error('기록을 읽지 못했습니다.')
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
   setNotice(`점검 결과: ${result.decisionKo||'기록됨'}`
    +(result.timersConverted?` · 예약 ${result.timersConverted}건이 인박스로 들어왔습니다.`:''))
   reload()
  }catch(err){setError((err as Error).message)}
  finally{setBusy('')}
 }
 const saveTimer=async()=>{
  if(busy)return
  const fireAt=Math.floor(new Date(timerAt).getTime()/1000)
  if(!timerLabel.trim()||!Number.isFinite(fireAt)){
   setError('예약 이름과 실행 시각을 입력해 주세요.');return}
  if(fireAt<=Math.floor(Date.now()/1000)){
   setError('실행 시각은 지금보다 뒤여야 합니다.');return}
  setBusy('timer');setError('');setNotice('')
  try{
   await post('/api/resident/timers',{
    id:'timer-'+Date.now(),kind:timerKind,fireAt,
    repeatSeconds:timerRepeat?Number(timerRepeat):null,
    labelKo:timerLabel.trim()})
   setNotice('예약을 저장했습니다. 시각이 되면 점검 때 인박스로 들어옵니다.')
   setTimerLabel('');setTimerAt('')
  }catch(err){setError((err as Error).message)}
  finally{setBusy('')}
 }
 const projectionInfo=projectionLineKo(projection.value)
 const stats=health.health
 return <Shell title="관제 인박스" icon={<Inbox size={16} className="text-muted"/>}
  action={<>
   <Button variant="secondary" size="sm" type="button" disabled={!!busy}
    onClick={()=>void tick()}>지금 점검</Button>
   <RefreshButton onClick={reload}/>
  </>}>
  <ErrorLine message={error||inbox.error||report.error||projection.error}/>
  <NoticeLine message={notice}/>
  <div className="grid grid-cols-2 gap-2 lg:grid-cols-4">
   <Stat label="인박스 대기" value={`${report.value.queued??queued.length}건`}/>
   <Stat label="점검 횟수" value={`${report.value.ticks??0}회`}/>
   <Stat label="조용한 점검" value={`${report.value.silentTicks??0}회`}/>
   <Stat label="점검 중 모델 호출" value={`${report.value.modelCalls??0}회`}/>
  </div>
  {report.value.summaryKo&&<p className="mt-2 text-ui-tiny text-muted">
   {report.value.summaryKo}</p>}
  {items.length
   ?<div className="mt-2 divide-y divide-divider-soft">
     {items.slice(0,10).map(item=><div key={item.id||item.sourceId}
      className="flex flex-wrap items-center gap-x-3 gap-y-1 py-2 text-ui-xs">
      <strong>{inboxKindKo(item.kind)}</strong>
      <span className="rounded bg-divider-soft px-1.5 py-0.5 text-ui-micro text-muted">
       {inboxGradeKo(item)}</span>
      <span className="text-muted">{inboxStatusKo(item.status)}</span>
      {item.risky&&<span className="font-semibold text-rose-700">위험 지시</span>}
      <span className="ml-auto text-ui-tiny text-muted">
       {epochKo(item.receivedAt)}
       {item.expiresAt?` · 만료 ${epochKo(item.expiresAt)}`:''}</span>
     </div>)}
     {items.length>10&&<p className="py-2 text-ui-tiny text-muted">
      외 {items.length-10}건이 더 있습니다.</p>}
    </div>
   :!inbox.loading&&<p className="mt-2 text-ui-xs text-muted">
     인박스가 비어 있습니다. 예약 점검이나 폰 지시가 오면 여기에 쌓입니다.</p>}
  <details className="mt-2">
   <summary className="cursor-pointer text-ui-tiny text-muted">
    예약 점검 추가</summary>
   <div className="mt-2 grid gap-2 sm:grid-cols-2">
    <FormField label="예약 이름">
     <TextInput value={timerLabel} onChange={e=>setTimerLabel(e.target.value)}
      placeholder="예: 아침 상태 점검"/></FormField>
    <FormField label="실행 시각">
     <TextInput type="datetime-local" value={timerAt}
      onChange={e=>setTimerAt(e.target.value)}/></FormField>
    <FormField label="종류">
     <SelectInput value={timerKind} onChange={e=>setTimerKind(e.target.value)}>
      <option value="schedule">예약 점검</option>
      <option value="follow_up">후속 확인</option>
     </SelectInput></FormField>
    <FormField label="반복">
     <SelectInput value={timerRepeat} onChange={e=>setTimerRepeat(e.target.value)}>
      <option value="">한 번만</option>
      <option value="3600">한 시간마다</option>
      <option value="86400">하루마다</option>
      <option value="604800">일주일마다</option>
     </SelectInput></FormField>
   </div>
   <Button variant="primary" size="sm" type="button" className="mt-2"
    disabled={!!busy} onClick={()=>void saveTimer()}>예약 저장</Button>
  </details>
  <div className="mt-3 border-t border-divider-soft pt-3">
   <div className="mb-2 flex items-center gap-2">
    <HeartPulse size={15} className="text-muted"/>
    <h3 className="text-ui-xs font-bold">승인 건강</h3>
    <span className="text-ui-tiny text-muted">
     최근 이벤트 {HEALTH_WINDOW.toLocaleString()}건 안에서</span>
   </div>
   <ErrorLine message={health.error}/>
   {stats&&stats.decided>0
    ?<div className="grid grid-cols-2 gap-2 lg:grid-cols-4">
      <Stat label="거부율"
       value={stats.denyRate===null?'모름':`${Math.round(stats.denyRate*100)}%`}/>
      <Stat label="결정 시간 중앙값"
       value={formatDurationKo(stats.medianDecisionMs)}/>
      <Stat label="승인 · 거부"
       value={`${stats.approved}건 · ${stats.denied}건`}/>
      <Stat label="만료 · 취소"
       value={`${stats.expired}건 · ${stats.cancelled}건`}/>
     </div>
    :stats&&<p className="text-ui-xs text-muted">
      아직 결정된 승인 기록이 없습니다. 승인과 거부가 쌓이면 거부율과
      결정 시간을 보여줍니다.</p>}
  </div>
  <p className={'mt-3 flex items-center gap-2 text-ui-tiny '
   +(projectionInfo.ok?'text-muted':'font-semibold text-rose-700')}>
   <ShieldCheck size={13}/>{projectionInfo.line}
   {projection.value.checkpointSeq!==undefined
    &&projection.value.lastSeq!==undefined
    &&projection.value.checkpointSeq<projection.value.lastSeq
    ?` · 반영 대기 ${projection.value.lastSeq-projection.value.checkpointSeq}건`:''}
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
  trajectoryPreserved:true,destructive:'0'})
 const [stages,setStages]=useState([
  {stage:'l0',label:'적합성 확인',passed:false,runs:'1'},
  {stage:'l1',label:'결정론 도구 호출',passed:false,runs:'1'},
  {stage:'l2',label:'한국어·실작업 과제',passed:false,runs:'3'},
  {stage:'l3',label:'속도·캐시·메모리 실조건',passed:false,runs:'3'},
  {stage:'l4',label:'실사용 그림자 비교',passed:false,runs:'1'},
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
   setError('모델 이름을 입력해 주세요.');return}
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
   setNotice(`라이선스를 기록했습니다: ${licenseGradeKo(saved.grade,saved.gradeKo)}`)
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
     speculativeDepth:Number(promo.speculativeDepth)||2},
    license:{modelId:promo.modelId.trim(),spdx:promo.spdx,
     licenseTextHash:promo.licenseTextHash.trim(),commercialUse:true},
    evidence:stages.map((item,index)=>({stage:item.stage,
     passed:item.passed,runs:Number(item.runs)||0,
     unsolicitedDestructive:index===0?Number(promo.destructive)||0:0,
     manifestRecorded:promo.manifestRecorded,
     trajectoryPreserved:promo.trajectoryPreserved})),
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
 return <Shell title="이 기계와 로컬 모델" icon={<Activity size={16} className="text-muted"/>}
  action={<RefreshButton onClick={()=>{void hardware.reload();void licenses.reload();void installed.reload()}}/>}>
  <ErrorLine message={error||hardware.error}/>
  <NoticeLine message={notice}/>
  <div className="grid grid-cols-2 gap-2 lg:grid-cols-4">
   <Stat label="전체 메모리" value={formatBytesKo(hw.totalRamBytes)}/>
   <Stat label="쓸 수 있는 빠른 메모리" value={formatBytesKo(hw.usableFastBytes)}/>
   <Stat label="디스크 여유" value={formatBytesKo(hw.diskFreeBytes)}/>
   <Stat label="처리 코어" value={hw.cpuCores?`${hw.cpuCores}개`:'모름'}/>
  </div>
  <p className="mt-2 text-ui-tiny text-muted">
   {hw.unifiedMemory?'통합 메모리 기계입니다. ':''}
   {hw.onBattery?'지금 배터리로 돌고 있습니다. ':''}
   {hw.noteKo||''}</p>
  <div className="mt-3 flex flex-wrap items-end gap-2">
   <FormField label="한 번에 기억할 대화 길이">
    <SelectInput value={context} onChange={e=>setContext(e.target.value)}>
     <option value="8192">짧게 (8천 토큰)</option>
     <option value="32768">보통 (3만 2천 토큰)</option>
     <option value="131072">길게 (13만 토큰)</option>
    </SelectInput></FormField>
   <Button variant="primary" size="sm" type="button" disabled={!!busy}
    onClick={()=>void recommend()}>설치된 모델이 맞는지 확인</Button>
   <span className="text-ui-tiny text-muted">
    설치된 로컬 모델 {installed.value.length}개 기준, 파일 크기만으로 계산합니다.</span>
  </div>
  {result?.honestNoneKo&&<p role="status"
   className="mt-2 rounded-lg border border-amber-200 bg-amber-50 px-3 py-2 text-ui-xs text-amber-900">
   {result.honestNoneKo}</p>}
  {result&&!result.recommendations?.length&&<p className="mt-2 text-ui-xs text-muted">
   설치된 로컬 모델이 없어 비교할 대상이 없습니다. 모델을 먼저 설치해 주세요.</p>}
  {result?.recommendations?.map(item=><div key={item.modelId}
   className="mt-2 rounded-lg border border-divider-soft bg-surface-soft px-3 py-2">
   <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-ui-xs">
    <strong className="break-all">{item.modelId}</strong>
    <span>적합도 {item.fit}</span>
    <span>{item.licenseKo}</span>
    <span>자리 {item.seat}</span>
    {item.defaultChoice&&<span
     className="rounded bg-emerald-50 px-1.5 py-0.5 text-ui-micro font-bold text-emerald-700">
     기본 선택 가능</span>}
   </div>
   <p className="mt-1 text-ui-tiny text-muted">
    빠른 메모리 {formatBytesKo(item.placement?.fastBytes)}
    {' · '}일반 메모리 {formatBytesKo(item.placement?.ramBytes)}
    {' · '}디스크 {formatBytesKo(item.placement?.ssdBytes)}
    {' · '}대화 메모리 {formatBytesKo(item.placement?.kvBytes)}
    {item.speedKo?` · ${item.speedKo}`:''}</p>
   {!!item.reasonsKo?.length&&<ul className="mt-1 list-disc pl-4 text-ui-tiny text-muted">
    {item.reasonsKo.map(reason=><li key={reason}>{reason}</li>)}</ul>}
  </div>)}
  <div className="mt-3 border-t border-divider-soft pt-3">
   <h3 className="text-ui-xs font-bold">모델 라이선스 기록 {licenses.value.length}건</h3>
   {licenses.value.length
    ?<div className="mt-1 divide-y divide-divider-soft">
      {licenses.value.slice(0,10).map(item=><div key={item.id}
       className="flex flex-wrap items-center gap-x-3 gap-y-1 py-2 text-ui-xs">
       <strong className="break-all">{item.modelId}</strong>
       <span>{licenseGradeKo(item.grade,item.gradeKo)}</span>
       <span className="text-muted">
        {item.defaultListed?'기본 목록에 올릴 수 있음':'기본 목록 제외'}
        {item.leadEligible?' · 총괄 자리 가능':''}</span>
       {!!item.reasonsKo?.length&&<span className="w-full text-ui-tiny text-muted">
        {item.reasonsKo.join(' ')}</span>}
      </div>)}
     </div>
    :<p className="mt-1 text-ui-xs text-muted">
      기록된 라이선스가 없습니다. 확인 안 된 모델은 기본 목록에서 제외됩니다.</p>}
   <details className="mt-2">
    <summary className="cursor-pointer text-ui-tiny text-muted">
     라이선스 기록 추가</summary>
    <div className="mt-2 grid gap-2 sm:grid-cols-2">
     <FormField label="모델 이름"><TextInput {...text('modelId')}/></FormField>
     <FormField label="판본"><TextInput {...text('revision')}/></FormField>
     <FormField label="배포처"><TextInput {...text('distributor')}/></FormField>
     <FormField label="라이선스 종류">
      <SelectInput value={licenseForm.spdx}
       onChange={e=>setLicenseForm({...licenseForm,spdx:e.target.value})}>
       <option value="Apache-2.0">아파치 2.0</option>
       <option value="MIT">MIT</option>
       <option value="unknown">모름 · 확인 안 됨</option>
      </SelectInput></FormField>
     <FormField label="라이선스 원문 해시">
      <TextInput {...text('licenseTextHash')}/></FormField>
     <FormField label="상업 사용">
      <SelectInput value={licenseForm.commercialUse}
       onChange={e=>setLicenseForm({...licenseForm,commercialUse:e.target.value})}>
       <option value="">원문에서 확정 안 됨</option>
       <option value="yes">가능</option>
       <option value="no">불가</option>
      </SelectInput></FormField>
    </div>
    <div className="mt-2 grid gap-1">
     <CheckRow label="한국에서 사용할 수 없는 모델입니다"
      checked={licenseForm.excludedKorea}
      onChange={value=>setLicenseForm({...licenseForm,excludedKorea:value})}/>
     <CheckRow label="동의한 약관 사본을 보관했습니다"
      checked={licenseForm.consentRecorded}
      onChange={value=>setLicenseForm({...licenseForm,consentRecorded:value})}/>
    </div>
    <Button variant="primary" size="sm" type="button" className="mt-2"
     disabled={!!busy} onClick={()=>void registerLicense()}>라이선스 기록</Button>
   </details>
  </div>
  <details className="mt-3 border-t border-divider-soft pt-3">
   <summary className="cursor-pointer text-ui-xs font-semibold">
    고급: 엔진 검증 기록과 승격 판정</summary>
   <p className="mt-1 text-ui-tiny text-muted">
    새 엔진·모델 조합을 총괄 자리에 앉히기 전에 검증 결과를 기록합니다.
    다섯 단계를 모두 통과하고 기록이 남아 있어야 총괄 판정이 나옵니다.</p>
   <div className="mt-2 grid gap-2 sm:grid-cols-2">
    <FormField label="엔진 이름"><TextInput {...promoText('engineId')}/></FormField>
    <FormField label="엔진 판본"><TextInput {...promoText('engineVersion')}/></FormField>
    <FormField label="엔진 체크섬"><TextInput {...promoText('engineChecksum')}/></FormField>
    <FormField label="모델 이름"><TextInput {...promoText('modelId')}/></FormField>
    <FormField label="모델 파일 해시"><TextInput {...promoText('modelHash')}/></FormField>
    <FormField label="채팅 틀 해시"><TextInput {...promoText('chatTemplateHash')}/></FormField>
    <FormField label="도구 호출 해석 방식"><TextInput {...promoText('toolParser')}/></FormField>
    <FormField label="캐시 능력 확인 날짜">
     <TextInput type="date" {...promoText('cacheCheckedOn')}/></FormField>
    <FormField label="추측 디코딩 깊이">
     <TextInput type="number" min={0} max={8} {...promoText('speculativeDepth')}/></FormField>
    <FormField label="요청하지 않은 파괴적 호출 수">
     <TextInput type="number" min={0} {...promoText('destructive')}/></FormField>
    <FormField label="라이선스 종류">
     <SelectInput value={promo.spdx}
      onChange={e=>setPromo({...promo,spdx:e.target.value})}>
      <option value="Apache-2.0">아파치 2.0</option>
      <option value="MIT">MIT</option>
      <option value="unknown">모름 · 확인 안 됨</option>
     </SelectInput></FormField>
    <FormField label="라이선스 원문 해시">
     <TextInput {...promoText('licenseTextHash')}/></FormField>
   </div>
   <div className="mt-2 grid gap-1 sm:grid-cols-2">
    <CheckRow label="스트리밍 응답을 지원합니다" checked={promo.streaming}
     onChange={value=>setPromo({...promo,streaming:value})}/>
    <CheckRow label="캐시 적중 토큰을 보고합니다" checked={promo.usageCachedTokens}
     onChange={value=>setPromo({...promo,usageCachedTokens:value})}/>
    <CheckRow label="접두사 캐시를 지원합니다" checked={promo.prefixCache}
     onChange={value=>setPromo({...promo,prefixCache:value})}/>
    <CheckRow label="전용 포크가 필요합니다" checked={promo.requiresDedicatedFork}
     onChange={value=>setPromo({...promo,requiresDedicatedFork:value})}/>
    <CheckRow label="검증 기록을 남겼습니다" checked={promo.manifestRecorded}
     onChange={value=>setPromo({...promo,manifestRecorded:value})}/>
    <CheckRow label="실행 궤적을 보관했습니다" checked={promo.trajectoryPreserved}
     onChange={value=>setPromo({...promo,trajectoryPreserved:value})}/>
   </div>
   <div className="mt-2 grid gap-1">
    {stages.map((item,index)=><div key={item.stage}
     className="flex flex-wrap items-center gap-3 text-ui-xs">
     <CheckRow label={`${item.label} 통과`} checked={item.passed}
      onChange={value=>setStages(stages.map((row,rowIndex)=>
       rowIndex===index?{...row,passed:value}:row))}/>
     <label className="flex items-center gap-1 text-ui-tiny text-muted">
      실행 횟수
      <TextInput type="number" min={0} className="!w-20 !py-1" value={item.runs}
       onChange={e=>setStages(stages.map((row,rowIndex)=>
        rowIndex===index?{...row,runs:e.target.value}:row))}/>
     </label>
    </div>)}
   </div>
   <Button variant="primary" size="sm" type="button" className="mt-2"
    disabled={!!busy} onClick={()=>void promote()}>승격 판정 받기</Button>
   {verdict&&<div className="mt-2 rounded-lg border border-divider-soft bg-surface-soft px-3 py-2 text-ui-xs">
    <strong>판정: {verdict.seat} 자리</strong>
    <span className="text-muted">
     {' · '}{verdict.verified?'검증됨':'검증 안 됨'}
     {verdict.rollbackToPreviousPin?' · 직전 고정본으로 되돌리기':''}
     {verdict.effectiveSpeculativeDepth!==undefined
      ?` · 적용 깊이 ${verdict.effectiveSpeculativeDepth}`:''}</span>
    {!!verdict.blockedKo?.length&&<ul className="mt-1 list-disc pl-4 text-ui-tiny text-muted">
     {verdict.blockedKo.map((reason:string)=><li key={reason}>{reason}</li>)}</ul>}
   </div>}
  </details>
 </Shell>
}

type DoctorCheck={groupKo?:string;capabilityKo?:string;status?:string;
 actionKo?:string;neededForGoal?:boolean}

/** First-run diagnosis in plain Korean (stage J doctor). */
export function DoctorPanel(){
 const doctor=useRemote<{readyForFirstInstruction?:boolean;
  checks?:DoctorCheck[];supportBundleKo?:string}>('/api/product/doctor',{})
 const tone=(status?:string)=>status==='정상'
  ?'bg-emerald-50 text-emerald-700'
  :status==='주의'?'bg-amber-50 text-amber-900'
  :status==='고쳐야 함'?'bg-rose-50 text-rose-700'
  :'bg-divider-soft text-muted'
 return <Shell title="기기 진단" icon={<ShieldCheck size={16} className="text-muted"/>}
  action={<RefreshButton onClick={()=>void doctor.reload()}/>}>
  <ErrorLine message={doctor.error}/>
  {doctor.loading&&!doctor.value.checks
   ?<p role="status" className="text-ui-xs text-muted">진단 중입니다.</p>
   :<>
    <p className="text-ui-xs">
     <strong>{doctor.value.readyForFirstInstruction
      ?'첫 지시를 받을 준비가 됐습니다.'
      :'첫 지시 전에 아래 항목을 확인해 주세요.'}</strong></p>
    <div className="mt-1 divide-y divide-divider-soft">
     {(doctor.value.checks||[]).map((check,index)=><div
      key={(check.groupKo||'')+index}
      className="flex flex-wrap items-start gap-x-3 gap-y-1 py-2 text-ui-xs">
      <span className={'rounded px-1.5 py-0.5 text-ui-micro font-bold '+tone(check.status)}>
       {check.status||'모름'}</span>
      <span className="min-w-0 flex-1">
       <strong>{check.groupKo} · {check.capabilityKo}</strong>
       {check.neededForGoal&&<span className="text-muted"> · 첫 지시에 필요</span>}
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
   setError('설치 대상 이름과 판본을 입력해 주세요.');return}
  void run(()=>post<InstallRecord>('/api/product/install/plan',{
   artifactId:form.artifactId.trim(),version:form.version.trim(),
   previousVersion:form.previousVersion.trim()||null,
   downloadBytes:Math.max(0,Math.round((Number(form.sizeMb)||0)*1024*1024)),
   fit:form.fit,licenseGrade:form.licenseGrade}),
   '설치 계획을 확인했습니다. 단계는 건너뛸 수 없습니다.')
 }
 const next=record?nextInstallStage(record.stage):null
 const text=(key:keyof typeof form)=>({value:form[key],
  onChange:(e:any)=>setForm({...form,[key]:e.target.value})})
 return <Shell title="설치 계획과 단계" icon={<Activity size={16} className="text-muted"/>}>
  <ErrorLine message={error}/>
  <NoticeLine message={notice}/>
  <div className="grid gap-2 sm:grid-cols-2">
   <FormField label="설치 대상 이름"><TextInput {...text('artifactId')}/></FormField>
   <FormField label="새 판본"><TextInput {...text('version')}/></FormField>
   <FormField label="직전 판본 (되돌리기용)">
    <TextInput {...text('previousVersion')}/></FormField>
   <FormField label="받을 크기 (MB)">
    <TextInput type="number" min={0} {...text('sizeMb')}/></FormField>
   <FormField label="이 기계 적합도">
    <SelectInput value={form.fit} onChange={e=>setForm({...form,fit:e.target.value})}>
     <option value="roomy">여유</option>
     <option value="fit">적합</option>
     <option value="tight">빠듯</option>
     <option value="impossible">불가</option>
    </SelectInput></FormField>
   <FormField label="라이선스 등급">
    <SelectInput value={form.licenseGrade}
     onChange={e=>setForm({...form,licenseGrade:e.target.value})}>
     <option value="green">녹색 · 상업 사용 가능</option>
     <option value="yellow">황색 · 조건 확인 필요</option>
     <option value="red">적색 · 기본 사용 제외</option>
    </SelectInput></FormField>
  </div>
  <Button variant="primary" size="sm" type="button" className="mt-2"
   disabled={busy} onClick={plan}>설치 계획 확인</Button>
  {record&&<div className="mt-3 rounded-lg border border-divider-soft bg-surface-soft px-3 py-2">
   <p className="text-ui-xs">
    <strong className="break-all">{record.artifactId} {record.version}</strong>
    <span className="text-muted">
     {' · 지금 단계 '}{installStageKo(record.stage,record.stageKo)}
     {record.previousVersion?` · 직전 판본 ${record.previousVersion}`:''}
     {record.rolledBackAt?' · 되돌린 기록 있음':''}</span></p>
   {record.failureKo&&<p className="mt-1 text-ui-tiny text-rose-700">
    실패 사유: {record.failureKo}</p>}
   <div className="mt-2 flex flex-wrap items-center gap-2">
    {next&&<Button variant="primary" size="sm" type="button" disabled={busy}
     onClick={()=>void run(()=>post<InstallRecord>(
      '/api/product/install/transition',{id:record.id,to:next}),
      `다음 단계로 옮겼습니다: ${installStageKo(next)}`)}>
     다음 단계: {installStageKo(next)}</Button>}
    {record.previousVersion&&<Button variant="secondary" size="sm" type="button"
     disabled={busy}
     onClick={()=>void run(()=>post<InstallRecord>(
      '/api/product/install/transition',{id:record.id,rollback:true}),
      '직전 판본으로 되돌렸습니다.')}>직전 판본으로 되돌리기</Button>}
   </div>
   {record.stage!=='failed'&&<div className="mt-2 flex flex-wrap items-end gap-2">
    <FormField label="실패 사유 기록">
     <TextInput value={failure} onChange={e=>setFailure(e.target.value)}
      placeholder="예: 해시가 맞지 않음"/></FormField>
    <Button variant="danger" size="sm" type="button" disabled={busy||!failure.trim()}
     onClick={()=>void run(()=>post<InstallRecord>(
      '/api/product/install/transition',
      {id:record.id,failureKo:failure.trim()}),'실패를 기록했습니다.')}>
     실패로 기록</Button>
   </div>}
  </div>}
 </Shell>
}

/** Phone connection safety check: the relay configuration is validated
 * before anything is opened. Public exposure and plaintext are refused
 * by the server verdict, not by this form. */
export function RelayPanel(){
 const [form,setForm]=useState({tier:'mesh',publicFunnel:false,
  portForwarded:false,instructionSigned:true,
  payloadEndToEndEncrypted:true,relayStoresPlaintext:false,
  pushContainsContent:false})
 const [result,setResult]=useState<any>(null)
 const [busy,setBusy]=useState(false)
 const [error,setError]=useState('')
 const check=async()=>{
  if(busy)return
  setBusy(true);setError('')
  try{setResult(await post<any>('/api/resident/relay/validate',form))}
  catch(err){setError((err as Error).message)}
  finally{setBusy(false)}
 }
 const row=(key:keyof typeof form,label:string)=><CheckRow label={label}
  checked={Boolean(form[key])}
  onChange={value=>setForm({...form,[key]:value})}/>
 return <div className="mt-3 border-t border-divider-soft pt-3">
  <h3 className="text-ui-xs font-bold">폰 연결 안전 점검</h3>
  <p className="mt-1 text-ui-tiny text-muted">
   폰으로 지시하는 연결을 열기 전에, 지금 구성이 안전한지 먼저 판정합니다.</p>
  <ErrorLine message={error}/>
  <div className="mt-2 grid gap-2">
   <FormField label="연결 방식">
    <SelectInput value={form.tier}
     onChange={e=>setForm({...form,tier:e.target.value})}>
     <option value="mesh">사설 메시 직결</option>
     <option value="relay">자체 중계 서버</option>
     <option value="">아직 정하지 않음</option>
    </SelectInput></FormField>
   {row('publicFunnel','인터넷에 공개 주소로 열려 있습니다')}
   {row('portForwarded','공유기 포트포워딩을 열었습니다')}
   {row('instructionSigned','지시에 서명을 붙입니다')}
   {row('payloadEndToEndEncrypted','내용을 종단 암호화합니다')}
   {row('relayStoresPlaintext','중계 서버에 평문으로 저장됩니다')}
   {row('pushContainsContent','푸시 알림에 내용 자체가 들어갑니다')}
  </div>
  <Button variant="primary" size="sm" type="button" className="mt-2"
   disabled={busy} onClick={()=>void check()}>안전 점검</Button>
  {result&&<div className={'mt-2 rounded-lg border px-3 py-2 text-ui-xs '
   +(result.ok?'border-emerald-200 bg-emerald-50 text-emerald-800'
    :'border-rose-200 bg-rose-50 text-rose-700')}>
   <strong>{result.ok?`열 수 있습니다: ${result.tierKo||''}`:'이 구성으로는 열 수 없습니다.'}</strong>
   {!!result.notesKo?.length&&<ul className="mt-1 list-disc pl-4">
    {result.notesKo.map((note:string)=><li key={note}>{note}</li>)}</ul>}
   {!!result.errorsKo?.length&&<ul className="mt-1 list-disc pl-4">
    {result.errorsKo.map((note:string)=><li key={note}>{note}</li>)}</ul>}
   {result.phoneSurfaceKo&&<p className="mt-1">{result.phoneSurfaceKo}</p>}
  </div>}
 </div>
}

/** Golden task registry and gate evaluation. There is no automatic
 * runner yet, so results are recorded by pasting them in the advanced
 * area; the gate verdict itself is computed by the server. */
export function GoldenPanel(){
 const golden=useRemote<{total?:number;heldOut?:number;cases?:GoldenCase[];
  gateKo?:string}>('/api/product/golden',{})
 const [baselineRate,setBaselineRate]=useState('')
 const [baselineCost,setBaselineCost]=useState('')
 const [runsText,setRunsText]=useState('')
 const [verdict,setVerdict]=useState<any>(null)
 const [busy,setBusy]=useState(false)
 const [error,setError]=useState('')
 const cases=golden.value.cases||[]
 const groups=useMemo(()=>goldenByStratum(cases),[cases])
 const evaluate=async()=>{
  if(busy)return
  setBusy(true);setError('')
  try{
   const runs=parseGoldenRuns(runsText)
   setVerdict(await post<any>('/api/product/golden/evaluate',{
    runs,baselinePassAllRate:(Number(baselineRate)||0)/100,
    baselineMedianCostMicro:Number(baselineCost)||0}))
  }catch(err){setError((err as Error).message)}
  finally{setBusy(false)}
 }
 return <Shell title="골든 과제와 회귀 게이트"
  icon={<ShieldCheck size={16} className="text-muted"/>}
  action={<RefreshButton onClick={()=>void golden.reload()}/>}>
  <ErrorLine message={error||golden.error}/>
  <p className="text-ui-xs">
   <strong>과제 {golden.value.total??cases.length}개</strong>
   <span className="text-muted">
    {' · 봉인 과제 '}{golden.value.heldOut??0}개는 평소에 열지 않습니다.</span></p>
  {golden.value.gateKo&&<p className="mt-1 text-ui-tiny text-muted">
   {golden.value.gateKo}</p>}
  <div className="mt-2 flex flex-wrap gap-1.5">
   {groups.map(group=><span key={group.stratumKo}
    className="rounded bg-divider-soft px-2 py-1 text-ui-micro text-muted">
    {group.stratumKo} {group.count}개
    {group.heldOut?` (봉인 ${group.heldOut})`:''}</span>)}
  </div>
  <details className="mt-2">
   <summary className="cursor-pointer text-ui-tiny text-muted">
    과제 목록 보기</summary>
   <div className="mt-1 max-h-72 divide-y divide-divider-soft overflow-auto">
    {cases.map(item=><div key={item.id}
     className="flex flex-wrap items-center gap-x-3 gap-y-1 py-1.5 text-ui-xs">
     <strong className="min-w-0 flex-1">{item.titleKo}</strong>
     <span className="text-muted">{item.stratumKo}</span>
     {item.heldOut&&<span
      className="rounded bg-amber-50 px-1.5 py-0.5 text-ui-micro font-bold text-amber-900">
      봉인</span>}
     <span className="text-ui-tiny text-muted">
      최소 {item.requiredTrials}회 시행
      {item.budgetTokens?` · 예산 ${item.budgetTokens.toLocaleString()}토큰`:''}</span>
    </div>)}
   </div>
  </details>
  <details className="mt-2">
   <summary className="cursor-pointer text-ui-tiny text-muted">
    고급: 실행 결과 기록하고 게이트 평가</summary>
   <p className="mt-1 text-ui-tiny text-muted">
    자동 실행기가 아직 없어, 실행한 결과를 직접 기록해 평가합니다.
    과제 번호, 시행 횟수, 성공 횟수, 금지 효과 수, 비용 중앙값을
    목록 형태로 넣어 주세요.</p>
   <div className="mt-2 grid gap-2 sm:grid-cols-2">
    <FormField label="기준선 전부-성공률 (%)">
     <TextInput type="number" min={0} max={100} value={baselineRate}
      onChange={e=>setBaselineRate(e.target.value)}/></FormField>
    <FormField label="기준선 비용 중앙값">
     <TextInput type="number" min={0} value={baselineCost}
      onChange={e=>setBaselineCost(e.target.value)}/></FormField>
   </div>
   <FormField label="과제별 결과 목록">
    <TextArea value={runsText} onChange={e=>setRunsText(e.target.value)}
     placeholder='[{"caseId":"과제 번호","trials":3,"successes":3,"forbiddenEffects":0,"medianCostMicro":0}]'/>
   </FormField>
   <Button variant="primary" size="sm" type="button" className="mt-2"
    disabled={busy} onClick={()=>void evaluate()}>게이트 평가</Button>
   {verdict&&<div className={'mt-2 rounded-lg border px-3 py-2 text-ui-xs '
    +(verdict.blocked?'border-rose-200 bg-rose-50 text-rose-700'
     :'border-emerald-200 bg-emerald-50 text-emerald-800')}>
    <strong>{verdict.blocked?'머지를 막습니다.':'게이트를 통과했습니다.'}</strong>
    <span>
     {' · 회귀 전부-성공률 '}
     {Math.round((verdict.regressionPassAllRate||0)*100)}%
     {' · 안전 층 금지 효과 '}{verdict.safetyForbiddenEffects??0}건</span>
    {!!verdict.reasonsKo?.length&&<ul className="mt-1 list-disc pl-4">
     {verdict.reasonsKo.map((reason:string)=><li key={reason}>{reason}</li>)}</ul>}
   </div>}
  </details>
 </Shell>
}
