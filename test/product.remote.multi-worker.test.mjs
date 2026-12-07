import {test} from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {randomUUID} from 'node:crypto';
import {openRemote,listenRemote} from '../src/product/remote.mjs';

test('two independent Pi worker identities obey real HTTP leases, fencing and restart review',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-two-workers-'));
 let coordinator=openRemote(join(dir,'jobs.sqlite')),server;
 const profiles=['worker-a','worker-b'].map(workerId=>({workerId,workerEpoch:randomUUID(),agents:['global:reader'],allowWrites:false}));
 const tokens=Object.fromEntries(profiles.map((p,i)=>[p.workerId,('test-secret-'+i+'-').padEnd(48,'X')]));
 try{
  server=await listenRemote(coordinator,{port:0,tokens});
  const origin='http://127.0.0.1:'+server.port;
  async function call(identity,action,body={},key=tokens[identity.workerId]){
   const response=await fetch(origin+'/v1/remote/'+action,{method:'POST',headers:{'content-type':'application/json','x-dominion-worker-id':identity.workerId,'x-dominion-remote-token':key},body:JSON.stringify({...identity,...body})});
   return {status:response.status,data:await response.json()};
  }
  for(const p of profiles)assert.equal((await call(p,'register',{agents:p.agents,allowWrites:false})).data.registered,true);
  assert.equal((await call(profiles[0],'claim',{},'invalid')).status,401);
  const created=profiles.map((p,i)=>coordinator.submit({teamId:'team-fixture',nodeId:'node-'+i,workerId:p.workerId,agentId:'global:reader',prompt:'Read only fixture '+i}));
  const claims=await Promise.all(profiles.map(p=>call(p,'claim')));
  assert.equal(claims[0].data.task.id,created[0].id);assert.equal(claims[1].data.task.id,created[1].id);
  assert.notEqual(claims[0].data.task.leaseId,claims[1].data.task.leaseId);
  assert.equal((await call(profiles[0],'renew',{taskId:created[1].id,leaseId:claims[1].data.task.leaseId})).status,409);
  assert.equal((await call(profiles[0],'renew',{taskId:created[0].id,leaseId:claims[0].data.task.leaseId})).status,200);
  const settled=await call(profiles[0],'settle',{taskId:created[0].id,leaseId:claims[0].data.task.leaseId,settlementId:randomUUID(),jobStatus:'completed',sessionId:'pi-worker-a-session',answer:'observed'});
  assert.equal(settled.data.status,'completed');
  await server.close();coordinator.close();
  coordinator=openRemote(join(dir,'jobs.sqlite'));
  coordinator.recover();
  assert.equal(coordinator.status(created[0].id).status,'completed');
  assert.equal(coordinator.status(created[1].id).status,'needs_review');
  server=await listenRemote(coordinator,{port:0,tokens});
  const endpoint='http://127.0.0.1:'+server.port;
  const r=await fetch(endpoint+'/v1/remote/register',{method:'POST',headers:{'content-type':'application/json','x-dominion-worker-id':profiles[1].workerId,'x-dominion-remote-token':tokens['worker-b']},body:JSON.stringify({...profiles[1],agents:['global:reader']})});
  assert.equal(r.status,200);
  assert.equal(coordinator.rpc('claim',profiles[1]).task,null);
  assert.ok(!JSON.stringify(coordinator.workers()).includes(tokens['worker-a']));
 }finally{await server?.close();coordinator.close();await rm(dir,{recursive:true,force:true})}
});
