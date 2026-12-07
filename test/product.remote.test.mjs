import {test} from 'node:test'
import assert from 'node:assert/strict'
import {mkdtemp,rm} from 'node:fs/promises'
import {tmpdir} from 'node:os'
import {join} from 'node:path'
import {randomUUID} from 'node:crypto'
import {setTimeout as delay} from 'node:timers/promises'
import {openRemote,listenRemote,remoteConfig} from '../src/product/remote.mjs'
import {openProductWork} from '../src/product/work.mjs'
const identity={workerId:'worker-b',workerEpoch:randomUUID()}
const token='test-token-0123456789-abcdefghijklm'
const registration={...identity,agents:['global:research']}
const input={teamId:'team',nodeId:'a',workerId:identity.workerId,agentId:'global:research',prompt:'research'}
test('remote listener authenticates dedicated worker, rejects browser access and never exposes desktop routes',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-remote-'));const remote=openRemote(join(dir,'db.sqlite'));let listener
 try{
  listener=await listenRemote(remote,{port:0,tokens:{'worker-b':token}})
  const base='http://127.0.0.1:'+listener.port
  const call=(path,body,headers={})=>fetch(base+path,{method:'POST',headers:{'content-type':'application/json','x-dominion-worker-id':'worker-b','x-dominion-remote-token':token,...headers},body:JSON.stringify(body)})
  assert.equal((await call('/v1/remote/register',registration,{'x-dominion-remote-token':'wrong'})).status,401)
  assert.equal((await call('/v1/remote/register',registration,{origin:'https://example.org'})).status,403)
  assert.equal((await call('/v1/remote/register',{...registration,workerId:'other'})).status,403)
  assert.equal((await call('/product-api/jobs',{})).status,404)
  assert.equal((await call('/v1/remote/register',registration)).status,200)
  assert.equal(remote.workers()[0].online,true)
  assert.throws(()=>remoteConfig({DOMINION_REMOTE_LISTEN:'0.0.0.0:4941',DOMINION_REMOTE_WORKER_TOKENS:JSON.stringify({'worker-b':token})}))
 }finally{await listener?.close();remote.close();await rm(dir,{recursive:true,force:true})}
})
test('remote lease fencing, cancellation and idempotent settlement survive restart',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-remote-lease-'));let clock=100000,remote=openRemote(join(dir,'db.sqlite'),{clock:()=>clock})
 try{
  remote.rpc('register',registration)
  const row=remote.submit(input),claim=remote.rpc('claim',identity).task
  assert.equal(claim.id,row.id);assert.equal(remote.rpc('claim',identity).task,null)
  const lease={...identity,taskId:claim.id,leaseId:claim.leaseId}
  assert.throws(()=>remote.rpc('renew',{...lease,workerEpoch:randomUUID()}))
  clock+=20000;assert.equal(remote.rpc('renew',lease).renewed,true)
  const receipt={...lease,settlementId:randomUUID(),jobStatus:'completed',answer:'real worker reply',sessionId:'native-s'}
  assert.equal(remote.rpc('settle',receipt).status,'completed')
  assert.equal(remote.rpc('settle',receipt).replayed,true)
  const other=remote.submit({...input,nodeId:'b'}),late=remote.rpc('claim',identity).task
  clock+=46000
  assert.equal(remote.status(other.id).status,'needs_review')
  assert.throws(()=>remote.rpc('settle',{...receipt,taskId:late.id,leaseId:late.leaseId,settlementId:randomUUID()}))
  remote.rpc('heartbeat',identity)
  const pending=remote.submit({...input,nodeId:'c'})
  remote.cancelTeam('team')
  assert.equal(remote.status(pending.id).status,'cancelled')
  remote.close();remote=openRemote(join(dir,'db.sqlite'),{clock:()=>clock})
  assert.equal(remote.status(row.id).answer,'real worker reply')
  assert.equal(remote.rpc('claim',identity).task,null)
 }finally{remote.close();await rm(dir,{recursive:true,force:true})}
})
async function until(fn){for(let i=0;i<180;i++){const x=fn();if(x)return x;await delay(50)}throw Error('timeout')}
test('team uses remote receipt only after explicit plan approval, then native Lead synthesis',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-remote-team-')),remote=openRemote(join(dir,'db.sqlite'))
 remote.rpc('register',registration)
 const calls=[]
 const pi={cwd:async()=>dir,catalog:async()=>({agents:[{id:'lead',name:'Lead',enabled:true}],models:[]}),run:async o=>{calls.push(o);await o.onSession(o.sessionId||'native-lead');return {sessionId:o.sessionId||'native-lead',text:calls.length===1?JSON.stringify({tasks:[{id:'a',agentId:'global:research',prompt:'research',readOnly:true,dependsOn:[]}]}):'summary',tokens:1}}}
 const work=openProductWork(join(dir,'db.sqlite'),pi,{remote})
 try{
  await work.startTeam({prompt:'goal',leadAgentId:'lead',workerAgentIds:['global:research'],remoteWorkerId:'worker-b'})
  const team=await until(()=>work.activityTeams().teams.find(t=>t.status==='awaiting_approval'))
  assert.equal(remote.rpc('claim',identity).task,null)
  work.teamControl(team.id,'resume')
  const claim=await until(()=>remote.rpc('claim',identity).task)
  remote.rpc('settle',{...identity,taskId:claim.id,leaseId:claim.leaseId,settlementId:randomUUID(),jobStatus:'completed',sessionId:'remote-session',answer:'research evidence'})
  const finished=await until(()=>work.activityTeams().teams.find(t=>t.status==='completed'))
  assert.equal(calls.length,2);assert.ok(calls[1].prompt.includes('research evidence'))
  assert.equal(finished.tasks[0].remoteSessionId,'remote-session');assert.equal(finished.verified,false)
 }finally{await work.close();remote.close();await rm(dir,{recursive:true,force:true})}
})
