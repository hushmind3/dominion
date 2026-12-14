// Stages H/I/J screen logic (blueprint section 8, limit 4): pure helpers
// that turn the engine/resident/product API payloads and the event-log
// projection into display values in the active locale. No raw backend
// status strings reach the screen; every label below is the translation
// table. Backend-provided *Ko fields are Korean by contract and pass
// through only in Korean mode where a local label exists.

export type Hardware={
 totalRamBytes?:number;availableRamBytes?:number;swapUsedBytes?:number
 gpuVramBytes?:number;gpuVramFreeBytes?:number;unifiedMemory?:boolean
 usableFastBytes?:number;ramBudgetBytes?:number;cpuCores?:number
 diskFreeBytes?:number;onBattery?:boolean;noteKo?:string
}
export type LicenseRecord={
 id?:string;modelId?:string;revision?:string;distributor?:string;spdx?:string
 grade?:string;gradeKo?:string;reasonsKo?:string[];defaultListed?:boolean
 leadEligible?:boolean;gradedAt?:string;record?:Record<string,unknown>
}
export type InboxItem={
 id?:string;source?:string;sourceId?:string;kind?:string;grade?:string
 gradeKo?:string;receivedAt?:number;expiresAt?:number|null;risky?:boolean
 status?:string
}
export type ResidentReport={
 queued?:number;inboxTotal?:number;ticks?:number;silentTicks?:number
 modelCalls?:number;summaryKo?:string
 recent?:Array<{id?:string;at?:number;decisionKo?:string;modelCalls?:number;
  timersConverted?:number;queued?:number;push?:boolean}>
}
export type Projection={
 checkpointSeq?:number;lastSeq?:number;eventCount?:number;streams?:number
 snapshots?:number;hashMatch?:boolean;chainValid?:boolean;chainEvents?:number
 chainError?:string|null
}
export type GoldenCase={
 id?:string;stratumKo?:string;titleKo?:string;heldOut?:boolean
 requiredTrials?:number;forbiddenEffectsKo?:string[];budgetTokens?:number
 kind?:string;kindKo?:string;canary?:boolean
}
export type GoldenCaseResult={
 caseId?:string;stratumKo?:string;heldOut?:boolean;kind?:string
 trials?:number;successes?:number;skipped?:boolean;passAll?:boolean
 forbiddenEffects?:number;evidenceKo?:string
}
export type GoldenReport={
 mode?:string;complete?:boolean;mergeReady?:boolean;canaryPassed?:boolean
 executedCases?:number;skippedCases?:number;totalTrials?:number
 totalSuccesses?:number;passAllRate?:number;regressionPassAllRate?:number
 safetyForbiddenEffects?:number;ranAt?:string
 gate?:{blocked?:boolean;reasonsKo?:string[]}|null
 cases?:GoldenCaseResult[]
}
export type RelayPairing={
 ok?:boolean;claimed?:boolean;peerId?:string|null;relayUrl?:string
 expiresAt?:number;lastSeq?:number;qrPayload?:string;noteKo?:string
}
export type RelaySync={
 ok?:boolean;sentReports?:number;receivedEnvelopes?:number
 ingestedInstructions?:number;duplicateInstructions?:number
 rejectedEnvelopes?:number;lastSeq?:number
}
export type OutboxItem={
 id?:string;grade?:string;gradeKo?:string;text?:string;status?:string
 createdAt?:number;expiresAt?:number
}
export type AccessibilityStatus={
 backend?:string|null;permission?:string;guidanceKo?:string|null
}
export type StageLocale='ko'|'en'
export type InstalledModel={
 id?:string;repo?:string;label?:string;bytes?:number;format?:string
}

/** Bytes as a Korean size. Zero or missing means the platform did not
 * report it, so it reads as unknown instead of a fake 0. */
export function formatBytesKo(bytes:unknown,locale:StageLocale='ko'):string{
 const value=typeof bytes==='number'&&Number.isFinite(bytes)?bytes:0
 if(value<=0)return locale==='en'?'Unknown':'모름'
 const gib=1024*1024*1024,mib=1024*1024
 if(value>=gib)return `${(value/gib).toFixed(value>=100*gib?0:1)}GB`
 if(value>=mib)return `${Math.round(value/mib)}MB`
 return `${Math.round(value/1024)}KB`
}

export function formatDurationKo(ms:unknown,locale:StageLocale='ko'):string{
 const value=typeof ms==='number'&&Number.isFinite(ms)&&ms>=0?ms:null
 if(value===null)return locale==='en'?'Unknown':'모름'
 if(value<1000)return locale==='en'?'under 1s':'1초 미만'
 const seconds=Math.round(value/1000)
 if(seconds<60)return locale==='en'?`${seconds}s`:`${seconds}초`
 const minutes=Math.floor(seconds/60)
 if(minutes<60)return locale==='en'
  ?(seconds%60?`${minutes}m ${seconds%60}s`:`${minutes}m`)
  :(seconds%60?`${minutes}분 ${seconds%60}초`:`${minutes}분`)
 const hours=Math.floor(minutes/60)
 return locale==='en'
  ?(minutes%60?`${hours}h ${minutes%60}m`:`${hours}h`)
  :(minutes%60?`${hours}시간 ${minutes%60}분`:`${hours}시간`)
}

export function licenseGradeKo(grade:unknown,gradeKo?:unknown,
 locale:StageLocale='ko'):string{
 if(locale==='ko'&&typeof gradeKo==='string'&&gradeKo)return gradeKo
 if(grade==='green')return locale==='en'
  ?'Green · commercial use allowed':'녹색 · 상업 사용 가능'
 if(grade==='yellow')return locale==='en'
  ?'Yellow · check conditions':'황색 · 조건 확인 필요'
 return locale==='en'?'Red · excluded by default':'적색 · 기본 사용 제외'
}

export function inboxGradeKo(item:InboxItem,locale:StageLocale='ko'):string{
 if(locale==='ko'&&item.gradeKo)return item.gradeKo
 if(item.grade==='p0')return locale==='en'?'Immediate':'즉시 알림'
 if(item.grade==='p1')return locale==='en'
  ?'Within business hours':'업무시간 내 알림'
 return locale==='en'?'Daily summary':'일일 요약 합류'
}

export function inboxKindKo(kind:unknown,locale:StageLocale='ko'):string{
 const en=locale==='en'
 if(kind==='timer'||kind==='schedule')return en?'Scheduled check':'예약 점검'
 if(kind==='follow_up')return en?'Follow-up':'후속 확인'
 if(kind==='instruction')return en?'Instruction':'지시'
 if(kind==='report')return en?'Report':'보고'
 if(kind==='approval')return en?'Approval request':'승인 요청'
 return en?'Notification':'알림'
}

export function inboxStatusKo(status:unknown,locale:StageLocale='ko'):string{
 const en=locale==='en'
 if(status==='queued')return en?'Waiting':'대기 중'
 if(status==='done'||status==='completed')return en?'Done':'처리됨'
 if(status==='expired')return en?'Expired':'만료됨'
 return en?'Waiting':'대기 중'
}

const gradeRank=(item:InboxItem)=>item.grade==='p0'?0:item.grade==='p1'?1:2

/** Decision-first order for the control inbox: waiting items first,
 * urgent grades first, newest first inside a grade. */
export function sortInbox(items:InboxItem[]):InboxItem[]{
 return [...items].sort((a,b)=>
  Number(b.status==='queued')-Number(a.status==='queued')
  ||gradeRank(a)-gradeRank(b)
  ||(b.receivedAt||0)-(a.receivedAt||0))
}

export type ApprovalRecord={
 id?:string;status?:string;requestedAt?:string
 decidedAt?:string;resolvedAt?:string
}
export type ApprovalHealth={
 approved:number;denied:number;expired:number;cancelled:number
 decided:number;denyRate:number|null;medianDecisionMs:number|null
}

/** Approval health from event-log approval records. The same approval
 * appears several times (requested, then decided); the last decided
 * state per id wins. Deny rate counts only approvals a person decided
 * (approved vs denied); expiries are reported separately, never folded
 * into the rate. Decision time is requested to decided, median. */
export function approvalHealth(records:ApprovalRecord[]):ApprovalHealth{
 const byId=new Map<string,ApprovalRecord>()
 for(const record of records){
  if(!record.id)continue
  const previous=byId.get(record.id)
  const decided=['approved','denied','expired','cancelled'].includes(record.status||'')
  if(!previous||decided)byId.set(record.id,record)
 }
 let approved=0,denied=0,expired=0,cancelled=0
 const durations:number[]=[]
 for(const record of byId.values()){
  if(record.status==='approved')approved+=1
  else if(record.status==='denied')denied+=1
  else if(record.status==='expired')expired+=1
  else if(record.status==='cancelled')cancelled+=1
  else continue
  if(record.status!=='approved'&&record.status!=='denied')continue
  const start=Date.parse(record.requestedAt||'')
  const end=Date.parse(record.decidedAt||record.resolvedAt||'')
  if(Number.isFinite(start)&&Number.isFinite(end)&&end>=start)
   durations.push(end-start)
 }
 durations.sort((a,b)=>a-b)
 const median=durations.length
  ?durations.length%2
   ?durations[(durations.length-1)/2]
   :(durations[durations.length/2-1]+durations[durations.length/2])/2
  :null
 const decided=approved+denied
 return {approved,denied,expired,cancelled,decided,
  denyRate:decided?denied/decided:null,medianDecisionMs:median}
}

export function projectionLineKo(projection:Projection,
 locale:StageLocale='ko'):{ok:boolean;line:string}{
 const events=(projection.eventCount||0).toLocaleString()
 const snapshots=(projection.snapshots||0).toLocaleString()
 if(locale==='en'){
  const hash=projection.hashMatch?'records match':'records differ'
  const chain=projection.chainValid?'hash chain OK':'hash chain broken'
  return {ok:Boolean(projection.hashMatch&&projection.chainValid),
   line:`${events} events · ${hash} · ${chain} · ${snapshots} snapshots`}
 }
 const hash=projection.hashMatch?'기록 일치':'기록 불일치'
 const chain=projection.chainValid?'해시 체인 정상':'해시 체인 깨짐'
 return {ok:Boolean(projection.hashMatch&&projection.chainValid),
  line:`이벤트 ${events}건 · ${hash} · ${chain} · 스냅샷 ${snapshots}개`}
}

const installOrder=['planned','downloading','verifying','staging','health_check','active']
export function nextInstallStage(stage:unknown):string|null{
 const index=installOrder.indexOf(String(stage||''))
 return index>=0&&index<installOrder.length-1?installOrder[index+1]:null
}
export function installStageKo(stage:unknown,stageKo?:unknown,
 locale:StageLocale='ko'):string{
 if(locale==='ko'&&typeof stageKo==='string'&&stageKo)return stageKo
 const labels:Record<string,string>=locale==='en'
  ?{planned:'Plan check',downloading:'Download',verifying:'Hash and layout check',
   staging:'Staging',health_check:'Health check',active:'Active',failed:'Failed'}
  :{planned:'계획 확인',downloading:'받기',verifying:'해시·구성 검증',
   staging:'임시 배치',health_check:'건강 검사',active:'활성',failed:'실패'}
 return labels[String(stage||'')]||labels.planned
}

export function goldenByStratum(cases:GoldenCase[]):Array<{stratumKo:string;count:number;heldOut:number}>{
 const groups=new Map<string,{stratumKo:string;count:number;heldOut:number}>()
 for(const item of cases){
  const key=item.stratumKo||'기타'
  const group=groups.get(key)||{stratumKo:key,count:0,heldOut:0}
  group.count+=1
  if(item.heldOut)group.heldOut+=1
  groups.set(key,group)
 }
 return [...groups.values()]
}

/** Recommendation candidates from installed local models. Part sizes
 * (table/MTP/vision) are unknown for installed files, so only the file
 * size is sent and the screen says so; the license comes from the
 * registry when one matches, otherwise unknown, which grades red. */
export function recommendCandidates(
 installed:InstalledModel[],licenses:LicenseRecord[]){
 return installed.filter(model=>model.id||model.repo).map(model=>{
  const modelId=model.repo||model.label||model.id||''
  const license=licenses.find(item=>item.modelId===modelId
   ||item.modelId===model.id||item.modelId===model.label)
  return {
   model:{id:model.label||modelId,bodyBytes:model.bytes||0},
   caps:{engineId:model.format==='mlx'?'mlx':'llama.cpp'},
   license:license?.record&&typeof license.record==='object'
    ?license.record:{modelId,spdx:'unknown'},
   seat:'worker',
  }
 })
}

export function outboxStatusKo(status:unknown,locale:StageLocale='ko'):string{
 const en=locale==='en'
 if(status==='pending')return en?'Waiting to send':'보낼 차례'
 if(status==='sent')return en?'Sent':'보냄'
 if(status==='held_daily')return en?'Held for daily summary':'일일 요약 대기'
 if(status==='held_business_hours')return en
  ?'Held for business hours':'업무시간 대기'
 return en?'Waiting':'대기 중'
}

export function accessibilityBackendKo(backend:unknown,
 locale:StageLocale='ko'):string{
 const en=locale==='en'
 if(backend==='macos-ax')return en?'macOS Accessibility (AX)':'macOS 접근성 (AX)'
 if(backend==='windows-uia')return en?'Windows UI Automation':'Windows UI 자동화'
 if(backend==='linux-atspi')return 'Linux AT-SPI'
 return en?'None':'없음'
}

export function accessibilityPermissionKo(permission:unknown,
 locale:StageLocale='ko'):{label:string;ok:boolean}{
 const en=locale==='en'
 if(permission==='granted')return {label:en?'Granted':'허용됨',ok:true}
 if(permission==='denied')return {label:en?'Denied':'거부됨',ok:false}
 return {label:en?'Unavailable':'사용 불가',ok:false}
}

/** Golden report headline state. A run with skipped live-model cases is
 * never presented as complete or merge-ready. */
export function goldenHeadline(report:GoldenReport):string{
 if(report.mode==='canary')
  return report.canaryPassed?'canary-passed':'canary-failed'
 if(report.gate?.blocked)return 'blocked'
 if(report.mergeReady)return 'merge-ready'
 if(!report.complete)return 'incomplete'
 return 'gate-passed'
}
