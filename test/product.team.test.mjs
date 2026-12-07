import {test} from 'node:test'
import assert from 'node:assert/strict'
import {mkdtemp,rm,writeFile} from 'node:fs/promises'
import {tmpdir} from 'node:os'
import {join} from 'node:path'
import {setTimeout as delay} from 'node:timers/promises'
import {parseTeamPlan,readyWave} from '../src/product/team-plan.mjs'
import {openProductWork} from '../src/product/work.mjs'
const make=(id,agentId,dependsOn=[],extra={})=>({id,agentId,dependsOn,prompt:'task '+id,readOnly:true,...extra})
const plan=tasks=>JSON.stringify({tasks})
test('team DAG rejects cycles, unknown workers, unauthorized remote routes and unverified writers',()=>{
 const roster=['a','b']
 assert.throws(()=>parseTeamPlan(plan([make('a','a',['b']),make('b','b',['a'])]),roster))
 assert.throws(()=>parseTeamPlan(plan([make('a','other')]),roster))
 assert.throws(()=>parseTeamPlan(plan([make('a','a',[],{remoteWorkerId:'other'})]),roster))
 assert.throws(()=>parseTeamPlan(plan([make('a','a',[],{readOnly:false})]),roster))
 const tasks=parseTeamPlan(plan([make('a','a'),make('b','b'),make('c','a',['a','b'],{readOnly:false,successCriteria:[{type:'file_equals',path:'out.txt',content:'done'}]})]),roster)
 assert.deepEqual(readyWave(tasks).map(t=>t.id),['a','b'])
 tasks[0].status='completed';tasks[1].status='failed'
 assert.deepEqual(readyWave(tasks),[])
})
const profiles=['lead','a','b'].map(id=>({id,name:id,enabled:true,model:'fixture',providerId:'fixture'}))
async function wait(fn){for(let i=0;i<150;i++){const x=fn();if(x)return x;await delay(50)}throw Error('wait timeout')}
test('team requires writer approval, persists real worker sessions and runs dependencies before synthesis (fixture Pi boundary)',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-team-')),db=join(dir,'product.sqlite')
 const tasks=[make('a','a'),make('b','b'),make('writer','b',['a','b'],{readOnly:false,successCriteria:[{type:'file_equals',path:'out.txt',content:'done'}]})]
 let n=0,active=0,peak=0;const calls=[]
 const pi={cwd:async()=>dir,catalog:async()=>({agents:profiles,models:[]}),run:async o=>{const sessionId=o.sessionId||'native-'+(++n);await o.onSession(sessionId);calls.push(o);let text='summary'
  if(o.prompt.includes('DAG를 계획'))text=plan(tasks)
  else if(o.prompt.includes('담당 작업: task writer')){assert.ok(o.prompt.includes('research result'));await writeFile(join(dir,'out.txt'),'done');text='writer result'}
  else if(o.prompt.includes('담당 작업:')){active++;peak=Math.max(peak,active);await delay(80);active--;text='research result'}
  return {sessionId,text,tokens:5,calls:1,evidence:{complete:true,receipts:[]}}
 }}
 let work=openProductWork(db,pi)
 try{
  const lead=await work.startTeam({prompt:'goal',leadAgentId:'lead',workerAgentIds:['a','b']})
  const team=await wait(()=>work.activityTeams().teams.find(t=>t.status==='awaiting_approval'))
  assert.equal(calls.length,1);assert.equal(team.tasks.every(t=>t.status==='assigned'),true)
  await work.close();work=openProductWork(db,pi)
  assert.equal(work.activityTeams().teams[0].status,'awaiting_approval')
  work.teamControl(team.id,'resume')
  const done=await wait(()=>work.activityTeams().teams.find(t=>t.status==='completed'))
  assert.equal(peak,2);assert.equal(calls.length,5)
  assert.ok(done.tasks.every(t=>t.sessionId&&t.status==='completed'))
  assert.equal(done.tasks.find(t=>t.id==='writer').verified,true);assert.equal(done.verified,false)
  assert.equal(work.getJob(lead.jobId).status,'completed')
  assert.equal(calls[1].strictTools,true);assert.equal(calls[2].strictTools,true);assert.equal(calls[4].sessionId,done.leadSessionId)
 }finally{await work.close();await rm(dir,{recursive:true,force:true})}
})
test('team blocks dependents after failed writer instead of claiming completion',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-team-fail-'));let n=0
 const tasks=[make('writer','a',[],{readOnly:false,successCriteria:[{type:'file_exists',path:'missing.txt'}]}),make('after','b',['writer'])]
 const pi={cwd:async()=>dir,catalog:async()=>({agents:profiles,models:[]}),run:async o=>{const sessionId='native-'+(++n);await o.onSession(sessionId);return {sessionId,text:o.prompt.includes('DAG를 계획')?plan(tasks):'done',tokens:1}}}
 const work=openProductWork(join(dir,'product.sqlite'),pi)
 try{
  const lead=await work.startTeam({prompt:'goal',leadAgentId:'lead',workerAgentIds:['a','b']})
  const team=await wait(()=>work.activityTeams().teams.find(t=>t.status==='awaiting_approval'))
  work.teamControl(team.id,'resume')
  const failed=await wait(()=>work.activityTeams().teams.find(t=>t.status==='needs_review'))
  assert.equal(n,2);assert.equal(failed.tasks[0].status,'failed');assert.equal(failed.tasks[1].status,'assigned')
  assert.equal(work.getJob(lead.jobId).status,'needs_review')
  assert.throws(()=>work.teamControl(team.id,'resume'))
 }finally{await work.close();await rm(dir,{recursive:true,force:true})}
})
