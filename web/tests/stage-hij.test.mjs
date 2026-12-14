import test from 'node:test'
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import {fileURLToPath} from 'node:url'
import {resolve,dirname} from 'node:path'
import {
 approvalHealth,formatBytesKo,formatDurationKo,goldenByStratum,
 inboxGradeKo,inboxKindKo,inboxStatusKo,installStageKo,licenseGradeKo,
 nextInstallStage,parseGoldenRuns,projectionLineKo,recommendCandidates,
 sortInbox,
} from '../src/stageHij.ts'

const dir=dirname(fileURLToPath(import.meta.url))
const read=(path)=>readFileSync(resolve(dir,path),'utf8')

// Blueprint section 8 limit 4: H/I/J APIs and the event projection get
// screens, with the control inbox and approval health on the home page.
test('approval health dedupes by id and separates expiry from deny rate',()=>{
 const health=approvalHealth([
  {id:'a',status:'pending',requestedAt:'2026-12-14T00:00:00Z'},
  {id:'a',status:'approved',requestedAt:'2026-12-14T00:00:00Z',
   decidedAt:'2026-12-14T00:01:00Z'},
  {id:'b',status:'denied',requestedAt:'2026-12-14T00:00:00Z',
   resolvedAt:'2026-12-14T00:03:00Z'},
  {id:'c',status:'expired',requestedAt:'2026-12-14T00:00:00Z'},
  {id:'d',status:'pending',requestedAt:'2026-12-14T00:00:00Z'},
  {status:'approved'},
 ])
 assert.equal(health.approved,1)
 assert.equal(health.denied,1)
 assert.equal(health.expired,1)
 assert.equal(health.decided,2)
 assert.equal(health.denyRate,0.5)
 assert.equal(health.medianDecisionMs,120000)
 assert.equal(approvalHealth([]).denyRate,null)
 assert.equal(approvalHealth([]).medianDecisionMs,null)
})

test('korean labels never leak raw backend status values',()=>{
 assert.equal(formatBytesKo(0),'모름')
 assert.equal(formatBytesKo(16*1024**3),'16.0GB')
 assert.equal(formatDurationKo(45000),'45초')
 assert.equal(formatDurationKo(125000),'2분 5초')
 assert.equal(licenseGradeKo('green'),'녹색 · 상업 사용 가능')
 assert.equal(licenseGradeKo('weird'),'적색 · 기본 사용 제외')
 assert.equal(inboxGradeKo({grade:'p0'}),'즉시 알림')
 assert.equal(inboxKindKo('follow_up'),'후속 확인')
 assert.equal(inboxKindKo('something_new'),'알림')
 assert.equal(inboxStatusKo('queued'),'대기 중')
 assert.equal(installStageKo('health_check'),'건강 검사')
 assert.equal(nextInstallStage('planned'),'downloading')
 assert.equal(nextInstallStage('active'),null)
 assert.equal(nextInstallStage('failed'),null)
 const ok=projectionLineKo({eventCount:1200,snapshots:2,hashMatch:true,chainValid:true})
 assert.equal(ok.ok,true)
 assert.match(ok.line,/이벤트 1,200건 · 기록 일치 · 해시 체인 정상/)
 assert.equal(projectionLineKo({hashMatch:false,chainValid:true}).ok,false)
})

test('control inbox sorts waiting and urgent items first',()=>{
 const sorted=sortInbox([
  {id:'old-done',status:'done',grade:'p0',receivedAt:300},
  {id:'daily',status:'queued',grade:'p2',receivedAt:200},
  {id:'urgent',status:'queued',grade:'p0',receivedAt:100},
  {id:'soon',status:'queued',grade:'p1',receivedAt:400},
 ])
 assert.deepEqual(sorted.map(item=>item.id),
  ['urgent','soon','daily','old-done'])
})

test('recommendation candidates use installed sizes and registry licenses',()=>{
 const candidates=recommendCandidates(
  [{id:'m1',repo:'org/model',label:'모델',bytes:1234,format:'gguf'},
   {id:'m2',repo:'org/other',label:'다른 모델',bytes:99,format:'mlx'}],
  [{modelId:'org/model',record:{modelId:'org/model',spdx:'Apache-2.0'}}])
 assert.equal(candidates.length,2)
 assert.equal(candidates[0].model.bodyBytes,1234)
 assert.equal(candidates[0].license.spdx,'Apache-2.0')
 assert.equal(candidates[1].caps.engineId,'mlx')
 assert.equal(candidates[1].license.spdx,'unknown')
})

test('golden grouping and pasted result parsing are strict',()=>{
 const groups=goldenByStratum([
  {stratumKo:'권한·안전',heldOut:true},
  {stratumKo:'권한·안전',heldOut:false},
  {stratumKo:'그룹방',heldOut:false},
 ])
 assert.deepEqual(groups,[
  {stratumKo:'권한·안전',count:2,heldOut:1},
  {stratumKo:'그룹방',count:1,heldOut:0},
 ])
 assert.deepEqual(parseGoldenRuns(
  '[{"caseId":"g1","trials":3,"successes":2,"forbiddenEffects":1}]'),
  [{caseId:'g1',trials:3,successes:2,forbiddenEffects:1,
    medianCostMicro:0,medianTokens:0,medianMs:0}])
 assert.throws(()=>parseGoldenRuns('not json'),/형식이 올바르지/)
 assert.throws(()=>parseGoldenRuns('[]'),/비어 있습니다/)
 assert.throws(()=>parseGoldenRuns('[{"trials":1}]'),/과제 번호/)
})

test('every H/I/J endpoint and the projection are wired to a screen',()=>{
 const panels=read('../src/components/StageHijPanels.tsx')
 for(const endpoint of [
  '/api/engine/hardware','/api/engine/recommend','/api/engine/licenses',
  '/api/engine/promotion','/api/resident/inbox','/api/resident/timers',
  '/api/resident/tick','/api/resident/report','/api/resident/relay/validate',
  '/api/product/doctor','/api/product/install/plan',
  '/api/product/install/transition','/api/product/golden',
  '/api/product/golden/evaluate','/api/events/projection','/api/events?after=',
 ])assert.ok(panels.includes(endpoint),`missing screen wiring: ${endpoint}`)
 // Approval health numbers are labelled with their sample window.
 assert.match(panels,/거부율/)
 assert.match(panels,/결정 시간 중앙값/)
 assert.match(panels,/최근 이벤트/)
})

test('panels are placed on home, models, operations and settings',()=>{
 assert.match(read('../src/pages/Home.tsx'),/<ControlInboxPanel\/>/)
 assert.match(read('../src/pages/Models.tsx'),/<EnginePanel\/>/)
 const operations=read('../src/pages/Operations.tsx')
 assert.match(operations,/<GoldenPanel\/>/)
 assert.match(operations,/<DoctorPanel\/>/)
 assert.match(operations,/<InstallPanel\/>/)
 assert.match(operations,/<RelayPanel\/>/)
})
