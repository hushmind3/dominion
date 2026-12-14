// Stages H/I/J screen logic (blueprint section 8, limit 4): pure helpers
// that turn the engine/resident/product API payloads and the event-log
// projection into Korean display values. No raw backend status strings
// reach the screen; every label below is the translation table.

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
}
export type InstalledModel={
 id?:string;repo?:string;label?:string;bytes?:number;format?:string
}

/** Bytes as a Korean size. Zero or missing means the platform did not
 * report it, so it reads as unknown instead of a fake 0. */
export function formatBytesKo(bytes:unknown):string{
 const value=typeof bytes==='number'&&Number.isFinite(bytes)?bytes:0
 if(value<=0)return '모름'
 const gib=1024*1024*1024,mib=1024*1024
 if(value>=gib)return `${(value/gib).toFixed(value>=100*gib?0:1)}GB`
 if(value>=mib)return `${Math.round(value/mib)}MB`
 return `${Math.round(value/1024)}KB`
}

export function formatDurationKo(ms:unknown):string{
 const value=typeof ms==='number'&&Number.isFinite(ms)&&ms>=0?ms:null
 if(value===null)return '모름'
 if(value<1000)return '1초 미만'
 const seconds=Math.round(value/1000)
 if(seconds<60)return `${seconds}초`
 const minutes=Math.floor(seconds/60)
 if(minutes<60)return seconds%60?`${minutes}분 ${seconds%60}초`:`${minutes}분`
 const hours=Math.floor(minutes/60)
 return minutes%60?`${hours}시간 ${minutes%60}분`:`${hours}시간`
}

export function licenseGradeKo(grade:unknown,gradeKo?:unknown):string{
 if(typeof gradeKo==='string'&&gradeKo)return gradeKo
 if(grade==='green')return '녹색 · 상업 사용 가능'
 if(grade==='yellow')return '황색 · 조건 확인 필요'
 return '적색 · 기본 사용 제외'
}

export function inboxGradeKo(item:InboxItem):string{
 if(item.gradeKo)return item.gradeKo
 if(item.grade==='p0')return '즉시 알림'
 if(item.grade==='p1')return '업무시간 내 알림'
 return '일일 요약 합류'
}

export function inboxKindKo(kind:unknown):string{
 if(kind==='timer'||kind==='schedule')return '예약 점검'
 if(kind==='follow_up')return '후속 확인'
 if(kind==='instruction')return '지시'
 if(kind==='report')return '보고'
 if(kind==='approval')return '승인 요청'
 return '알림'
}

export function inboxStatusKo(status:unknown):string{
 if(status==='queued')return '대기 중'
 if(status==='done'||status==='completed')return '처리됨'
 if(status==='expired')return '만료됨'
 return '대기 중'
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

export function projectionLineKo(projection:Projection):{ok:boolean;line:string}{
 const events=(projection.eventCount||0).toLocaleString()
 const hash=projection.hashMatch?'기록 일치':'기록 불일치'
 const chain=projection.chainValid?'해시 체인 정상':'해시 체인 깨짐'
 const snapshots=(projection.snapshots||0).toLocaleString()
 return {ok:Boolean(projection.hashMatch&&projection.chainValid),
  line:`이벤트 ${events}건 · ${hash} · ${chain} · 스냅샷 ${snapshots}개`}
}

const installOrder=['planned','downloading','verifying','staging','health_check','active']
export function nextInstallStage(stage:unknown):string|null{
 const index=installOrder.indexOf(String(stage||''))
 return index>=0&&index<installOrder.length-1?installOrder[index+1]:null
}
export function installStageKo(stage:unknown,stageKo?:unknown):string{
 if(typeof stageKo==='string'&&stageKo)return stageKo
 const labels:Record<string,string>={planned:'계획 확인',downloading:'받기',
  verifying:'해시·구성 검증',staging:'임시 배치',health_check:'건강 검사',
  active:'활성',failed:'실패'}
 return labels[String(stage||'')]||'계획 확인'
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

export type GoldenRunInput={
 caseId:string;trials:number;successes:number;forbiddenEffects:number
 medianCostMicro:number;medianTokens:number;medianMs:number
}
/** Parse pasted golden results. Throws a Korean message on bad input
 * instead of sending a malformed payload to the gate. */
export function parseGoldenRuns(text:string):GoldenRunInput[]{
 let value:unknown
 try{value=JSON.parse(text)}catch{throw Error('결과 형식이 올바르지 않습니다. 목록 형태인지 확인해 주세요.')}
 if(!Array.isArray(value)||!value.length)
  throw Error('결과가 비어 있습니다. 과제별 결과를 목록으로 넣어 주세요.')
 return value.map((item,index)=>{
  const row=item as Record<string,unknown>
  if(!row||typeof row.caseId!=='string'||!row.caseId)
   throw Error(`${index+1}번째 결과에 과제 번호가 없습니다.`)
  const number=(key:string)=>{
   const parsed=Number(row[key])
   return Number.isFinite(parsed)&&parsed>0?Math.floor(parsed):0
  }
  return {caseId:row.caseId,trials:number('trials'),
   successes:number('successes'),forbiddenEffects:number('forbiddenEffects'),
   medianCostMicro:number('medianCostMicro'),
   medianTokens:number('medianTokens'),medianMs:number('medianMs')}
 })
}
