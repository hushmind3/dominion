import {test} from 'node:test'
import assert from 'node:assert/strict'
import {mkdtemp,writeFile,rm,symlink} from 'node:fs/promises'
import {tmpdir} from 'node:os'
import {join} from 'node:path'
import {setTimeout as delay} from 'node:timers/promises'
import {validateCriteria,prepareCriteria,nativeReceipts,evaluateCriteria} from '../src/product/verification.mjs'
import {openProductWork} from '../src/product/work.mjs'

const pair=(id,name,input={},isError=false)=>[{role:'assistant',content:[{type:'toolCall',toolCallId:id,toolName:name,input}]},{role:'toolResult',toolCallId:id,toolName:name,isError,content:[]}]
test('acceptance: actual bytes and baseline, path confinement, forged criteria discarded',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-verify-'))
 try{
  const p=join(dir,'out.txt')
  await writeFile(p,'old')
  const checks=prepareCriteria(dir,validateCriteria([{type:'file_changed',path:'out.txt',baseline:{kind:'absent'}},{type:'file_equals',path:'out.txt',content:'new'}]))
  assert.equal(checks[0].baseline.kind,'file')
  assert.equal(evaluateCriteria(dir,checks).taskOutcome,'failed')
  await writeFile(p,'new')
  assert.equal(evaluateCriteria(dir,checks).taskOutcome,'succeeded')
  assert.equal(evaluateCriteria(dir,[]).taskOutcome,'answered_unverified')
  assert.throws(()=>validateCriteria([{type:'file_exists',path:'../out.txt'}]))
  await symlink(p,join(dir,'link'))
  assert.equal(evaluateCriteria(dir,[{type:'file_exists',path:'link'}]).taskOutcome,'failed')
  assert.equal(evaluateCriteria(dir,[{type:'file_absent',path:'not-there'}]).taskOutcome,'succeeded')
 }finally{await rm(dir,{recursive:true,force:true})}
})
test('acceptance: native normalized receipts, no text-only success, stale commands invalidated',()=>{
 const checks=validateCriteria([{type:'tool_succeeded',tool:'bash'}],'npm test')
 assert.equal(evaluateCriteria('.',checks).taskOutcome,'failed')
 const ok=nativeReceipts(pair('t','bash',{command:'npm test'}))
 assert.equal(evaluateCriteria('.',checks,ok).taskOutcome,'succeeded')
 const stale=nativeReceipts([...pair('t','bash',{command:'npm test'}),...pair('w','edit',{path:'a'})])
 assert.equal(evaluateCriteria('.',checks,stale).taskOutcome,'failed')
 const failure=nativeReceipts(pair('t','bash',{command:'npm test'},true))
 assert.equal(evaluateCriteria('.',checks,failure).taskOutcome,'failed')
 assert.equal(nativeReceipts([{role:'toolResult',toolCallId:'missing',toolName:'bash',isError:false}]).complete,false)
 assert.equal(nativeReceipts(pair('t','bash',{command:'npm test'}).slice(0,1)).complete,false)
})
async function terminal(work,id){for(let i=0;i<150;i++){const j=work.getJob(id);if(['completed','failed','needs_review','cancelled'].includes(j.status))return j;await delay(50)}throw Error('timeout')}
test('verified scheduled task outcomes, explicit adoption and bounded reuse of observed improvements',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-verify-job-'));let n=0,write=false
 const pi={cwd:async()=>dir,catalog:async()=>({agents:[{id:'agent-a',name:'A',enabled:true}],models:[]}),run:async o=>{const sessionId='fixture-'+(++n);await o.onSession(sessionId);if(write)await writeFile(join(dir,'out.txt'),'done');return {sessionId,text:'완료했습니다',tokens:5,calls:1,evidence:{complete:true,receipts:[]}}}}
 const work=openProductWork(join(dir,'product.sqlite'),pi)
 try{
  const input={prompt:'작업',agentId:'agent-a',toolsEnabled:true,successCriteria:[{type:'file_equals',path:'out.txt',content:'done'}]}
  const run=async()=>terminal(work,(await work.createJob({input})).id)
  const first=await run();assert.equal(first.status,'failed');assert.equal(first.result.taskOutcome,'failed')
  const improvement=work.improvements()[0];assert.equal(improvement.status,'proposed');assert.equal(improvement.uses,0)
  work.decideImprovement(improvement.id,'approve')
  write=true;const second=await run();assert.equal(second.status,'completed');assert.equal(second.result.taskOutcome,'succeeded');assert.deepEqual(second.appliedImprovementIds,[improvement.id])
  assert.equal(work.improvements()[0].successes,1)
  const stats=work.growth().agents[0].growth;assert.equal(stats.ratedRuns,2);assert.equal(stats.successRate,0.5)
  const unverified=await terminal(work,(await work.createJob({input:{prompt:'hello',agentId:'agent-a'}})).id);assert.equal(unverified.result.taskOutcome,'answered_unverified')
  assert.equal(work.growth().agents[0].growth.ratedRuns,2)
  assert.equal(work.experience().length,2)
 }finally{await work.close();await rm(dir,{recursive:true,force:true})}
})

test('failed Pi job requires explicit review and enqueues exactly one fresh native session',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-retry-job-'));let runs=0,shouldSucceed=false
 const pi={cwd:async()=>dir,catalog:async()=>({agents:[],models:[]}),run:async input=>{const sessionId='run-'+(++runs);input.onSession?.(sessionId);if(shouldSucceed)await writeFile(join(dir,'accepted.txt'),'done');return {sessionId,text:'done',tokens:2,calls:1,evidence:{complete:true,receipts:[]}}}}
 const work=openProductWork(join(dir,'products.sqlite'),pi)
 try{
  const first=await terminal(work,(await work.createJob({input:{prompt:'write file',workspaceDir:dir,toolsEnabled:true,successCriteria:[{type:'file_equals',path:'accepted.txt',content:'done'}]}})).id)
  assert.equal(first.status,'failed')
  await assert.rejects(()=>work.retryJob(first.id,{}),{status:400})
  shouldSucceed=true
  const fresh=await work.retryJob(first.id,{confirm:true})
  assert.equal(fresh.retryOf,first.id);assert.notEqual(fresh.id,first.id)
  assert.equal(work.getJob(first.id).retriedBy,fresh.id)
  await assert.rejects(()=>work.retryJob(first.id,{confirm:true}),{status:409})
  const second=await terminal(work,fresh.id)
  assert.equal(second.status,'completed');assert.equal(second.nativeSessionId,'run-2')
  assert.equal(work.getJob(first.id).status,'failed')
 }finally{await work.close();await rm(dir,{recursive:true,force:true})}
})

test('explicit bounded Pi recurring schedule has one future successor and no catch-up burst',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-recurring-test-'));let executed=0
 const pi={cwd:async()=>dir,catalog:async()=>({agents:[],models:[]}),run:async o=>{await o.onSession('native-'+(++executed));return {sessionId:'native-'+executed,text:'answer',tokens:1,calls:1,evidence:{complete:true,receipts:[]}}}}
 const work=openProductWork(join(dir,'product.sqlite'),pi)
 try{
  const input={prompt:'bounded recurrence',workspaceDir:dir,toolsEnabled:false}
  await assert.rejects(()=>work.createJob({input,repeat:{everyMinutes:15,maxRuns:3}}),{status:400})
  await assert.rejects(()=>work.createJob({input,confirmRepeat:true,repeat:{everyMinutes:1,maxRuns:3}}),{status:400})
  await assert.rejects(()=>work.createJob({input,confirmRepeat:true,repeat:{everyMinutes:15,maxRuns:101}}),{status:400})
  const first=await terminal(work,(await work.createJob({input,repeat:{everyMinutes:15,maxRuns:3},confirmRepeat:true})).id)
  assert.equal(first.status,'completed');assert.ok(first.nextRepeatId)
  const queued=work.getJob(first.nextRepeatId)
  assert.equal(queued.status,'queued');assert.equal(queued.repeat.remaining,1);assert.equal(queued.repeat.sequence,2)
  assert.ok(Date.parse(queued.runAt)>Date.now()+14*60000)
  assert.equal(work.jobs().length,2);assert.equal(executed,1)
  assert.equal(work.cancel(queued.id).status,'cancelled')
  assert.equal(work.jobs().length,2)
 }finally{await work.close();await rm(dir,{recursive:true,force:true})}
})
