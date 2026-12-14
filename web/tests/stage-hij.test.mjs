import test from 'node:test'
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import {fileURLToPath} from 'node:url'
import {resolve,dirname} from 'node:path'
import {
 accessibilityBackendKo,accessibilityPermissionKo,approvalHealth,
 formatBytesKo,formatDurationKo,goldenByStratum,goldenHeadline,
 inboxGradeKo,inboxKindKo,inboxStatusKo,installStageKo,licenseGradeKo,
 nextInstallStage,outboxStatusKo,projectionLineKo,recommendCandidates,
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

test('golden grouping is exact and skipped runs never read as complete',()=>{
 const groups=goldenByStratum([
  {stratumKo:'권한·안전',heldOut:true},
  {stratumKo:'권한·안전',heldOut:false},
  {stratumKo:'그룹방',heldOut:false},
 ])
 assert.deepEqual(groups,[
  {stratumKo:'권한·안전',count:2,heldOut:1},
  {stratumKo:'그룹방',count:1,heldOut:0},
 ])
 assert.equal(goldenHeadline({mode:'canary',canaryPassed:true}),
  'canary-passed')
 assert.equal(goldenHeadline({mode:'canary',canaryPassed:false}),
  'canary-failed')
 assert.equal(goldenHeadline({mode:'run',complete:false,mergeReady:false}),
  'incomplete')
 assert.equal(goldenHeadline({mode:'run',complete:true,mergeReady:true}),
  'merge-ready')
 assert.equal(goldenHeadline({mode:'run',complete:false,
  gate:{blocked:true}}),'blocked')
})

test('relay and accessibility labels are localized, never raw status',()=>{
 assert.equal(outboxStatusKo('pending'),'보낼 차례')
 assert.equal(outboxStatusKo('held_daily','en'),
  'Held for daily summary')
 assert.equal(accessibilityBackendKo('macos-ax'),'macOS 접근성 (AX)')
 assert.equal(accessibilityBackendKo(null,'en'),'None')
 assert.deepEqual(accessibilityPermissionKo('granted'),
  {label:'허용됨',ok:true})
 assert.deepEqual(accessibilityPermissionKo('denied','en'),
  {label:'Denied',ok:false})
 assert.equal(accessibilityPermissionKo('weird').ok,false)
 assert.equal(formatBytesKo(0,'en'),'Unknown')
 assert.equal(formatDurationKo(45000,'en'),'45s')
 assert.equal(licenseGradeKo('green','녹색','en'),
  'Green · commercial use allowed')
 assert.equal(inboxKindKo('instruction','en'),'Instruction')
 assert.match(projectionLineKo(
  {eventCount:5,snapshots:1,hashMatch:true,chainValid:true},'en').line,
  /5 events · records match/)
})

test('every H/I/J endpoint and the projection are wired to a screen',()=>{
 const panels=read('../src/components/StageHijPanels.tsx')
 for(const endpoint of [
  '/api/engine/hardware','/api/engine/recommend','/api/engine/licenses',
  '/api/engine/promotion','/api/resident/inbox','/api/resident/timers',
  '/api/resident/tick','/api/resident/report',
  '/api/resident/relay/pairing','/api/resident/relay/sync',
  '/api/resident/relay/report','/api/resident/outbox',
  '/api/accessibility/status',
  '/api/product/doctor','/api/product/install/plan',
  '/api/product/install/transition','/api/product/golden',
  '/api/product/golden/run','/api/product/golden/canary',
  '/api/events/projection','/api/events?after=',
 ])assert.ok(panels.includes(endpoint),`missing screen wiring: ${endpoint}`)
 // Approval health numbers are labelled with their sample window.
 assert.match(panels,/stage\.health\.denyRate/)
 assert.match(panels,/stage\.health\.median/)
 assert.match(panels,/stage\.health\.window/)
 // No pasted-JSON golden results and no self-reported relay safety form:
 // the server runner and the real pairing/sync APIs are the only paths.
 assert.doesNotMatch(panels,/parseGoldenRuns|golden\/evaluate|TextArea/)
 assert.doesNotMatch(panels,/relay\/validate|publicFunnel|portForwarded/)
 assert.match(panels,/stage\.golden\.runCanary/)
 assert.match(panels,/stage\.golden\.runAll/)
 assert.match(panels,/stage\.relay\.startPairing/)
 assert.match(panels,/stage\.a11y\.title/)
})

test('panels are placed on home, models, operations and settings',()=>{
 assert.match(read('../src/pages/Home.tsx'),/<ControlInboxPanel\/>/)
 assert.match(read('../src/pages/Models.tsx'),/<EnginePanel\/>/)
 const operations=read('../src/pages/Operations.tsx')
 assert.match(operations,/<GoldenPanel\/>/)
 assert.match(operations,/<DoctorPanel\/>/)
 assert.match(operations,/<InstallPanel\/>/)
 assert.match(operations,/<RelayPanel\/>/)
 assert.match(operations,/<AccessibilityPanel\/>/)
 // Settings are a section list with one group shown at a time, not a
 // grid of nested folded boxes.
 assert.doesNotMatch(operations,/columns-/)
 assert.match(operations,/settingsTab==='general'/)
 assert.match(operations,/settingsTab==='advanced'/)
 // Home empty state and model search carry no forced blank height.
 assert.doesNotMatch(read('../src/pages/Home.tsx'),/h-32/)
 assert.doesNotMatch(read('../src/components/ModelExplorer.tsx'),
  /min-h-\[560px\]/)
})

test('stage panel strings live in both locale packs',()=>{
 const ko=read('../src/i18n/ko.ts'),en=read('../src/i18n/en.ts')
 for(const key of ['stage.golden.runCanary','stage.relay.startPairing',
  'stage.a11y.title','stage.inbox.title','home.card.running',
  'ops.perm.fullDesc','models.ui.memoryFit']){
  assert.ok(ko.includes(`"${key}"`),`ko missing ${key}`)
  assert.ok(en.includes(`"${key}"`),`en missing ${key}`)
 }
 // Panel chrome is i18n-driven: only backend-contract Korean remains.
 const panels=read('../src/components/StageHijPanels.tsx')
 const korean=panels.split('\n')
  .filter(line=>/[\uac00-\ud7a3]/.test(line))
 assert.ok(korean.length<=4,`hardcoded Korean lines: ${korean.length}`)
})
