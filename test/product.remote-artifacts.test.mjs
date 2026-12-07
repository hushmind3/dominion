import {test} from 'node:test'
import assert from 'node:assert/strict'
import {mkdtemp,rm,writeFile,readFile,symlink} from 'node:fs/promises'
import {tmpdir} from 'node:os'
import {join} from 'node:path'
import {randomUUID} from 'node:crypto'
import {setTimeout as delay} from 'node:timers/promises'
import {artifactBaseline,artifactReview,applyArtifact,sha256,validateArtifactPaths} from '../src/product/remote-artifacts.mjs'
import {openRemote} from '../src/product/remote.mjs'
import {openProductWork} from '../src/product/work.mjs'
test('artifact approval binds exact content, baseline and path; reject stale preview and symlink',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-artifact-'))
 try{
  const p=join(dir,'out.txt');await writeFile(p,'old\n')
  const task={id:'t',teamId:'team',artifactBases:artifactBaseline(dir,['out.txt']),artifacts:[{path:'out.txt',content:'new\r\n',sha256:sha256('new\r\n')}]}
  const preview=artifactReview(dir,task);assert.equal(await readFile(p,'utf8'),'old\n')
  assert.throws(()=>applyArtifact(dir,task,'bad'))
  await writeFile(p,'other');assert.throws(()=>applyArtifact(dir,task,preview.reviewDigest))
  assert.equal(await readFile(p,'utf8'),'other')
  await writeFile(p,'old\n');assert.equal(applyArtifact(dir,task,preview.reviewDigest).changed,true)
  assert.equal(await readFile(p,'utf8'),'new\r\n')
  await symlink(p,join(dir,'link.txt'));assert.throws(()=>artifactBaseline(dir,['link.txt']))
  for(const path of ['../outside','.git/config','.env','a\\b','C:/x','a/../b'])assert.throws(()=>validateArtifactPaths([path],false))
  assert.throws(()=>validateArtifactPaths(['a','b'],false))
 }finally{await rm(dir,{recursive:true,force:true})}
})
async function until(fn){for(let i=0;i<240;i++){const x=fn();if(x)return x;await delay(50)}throw Error('timeout')}
test('remote Writer receipt gates dependent tasks until approved exact local merge',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-artifact-team-')),remote=openRemote(join(dir,'db.sqlite'))
 const identity={workerId:'worker-b',workerEpoch:randomUUID()},agent='global:writer'
 remote.rpc('register',{...identity,agents:[agent],allowWrites:true})
 await writeFile(join(dir,'out.txt'),'old')
 const calls=[]
 const pi={cwd:async()=>dir,catalog:async()=>({agents:[{id:'lead',name:'Lead',enabled:true}],models:[]}),run:async o=>{calls.push(o);await o.onSession(o.sessionId||'native-lead');return {sessionId:o.sessionId||'native-lead',text:calls.length===1?JSON.stringify({tasks:[{id:'writer',agentId:agent,prompt:'write',readOnly:false,dependsOn:[],artifactPaths:['out.txt'],successCriteria:[{type:'file_equals',path:'out.txt',content:'new'}]},{id:'after',agentId:agent,prompt:'inspect',readOnly:true,dependsOn:['writer']}]}):'summary',tokens:1}}}
 const work=openProductWork(join(dir,'db.sqlite'),pi,{remote})
 try{
  await work.startTeam({prompt:'goal',leadAgentId:'lead',workerAgentIds:[agent],remoteWorkerId:'worker-b',remoteWrites:true})
  const team=await until(()=>work.activityTeams().teams.find(t=>t.status==='awaiting_approval'))
  work.teamControl(team.id,'resume')
  const claim=await until(()=>remote.rpc('claim',identity).task)
  assert.equal(claim.readOnly,false);assert.equal(claim.artifactBases[0].expectedSha256,sha256('old'))
  const report={...identity,taskId:claim.id,leaseId:claim.leaseId,settlementId:randomUUID(),jobStatus:'completed',sessionId:'remote-writer',answer:'done'}
  assert.throws(()=>remote.rpc('settle',{...report,artifacts:[{path:'out.txt',content:'new',sha256:'invalid'}]}))
  remote.rpc('settle',{...report,artifacts:[{path:'out.txt',content:'new',sha256:sha256('new')}]})
  await until(()=>work.activityTeams().teams.find(t=>t.status==='awaiting_artifacts'))
  assert.equal(await readFile(join(dir,'out.txt'),'utf8'),'old')
  assert.equal(remote.rpc('claim',identity).task,null)
  const preview=work.reviewRemoteArtifact(team.id,claim.id)
  assert.throws(()=>work.decideRemoteArtifact(team.id,claim.id,{approved:true,reviewDigest:'bad'}))
  assert.equal(work.decideRemoteArtifact(team.id,claim.id,{approved:true,reviewDigest:preview.reviewDigest}).status,'applied')
  assert.equal(await readFile(join(dir,'out.txt'),'utf8'),'new')
  const after=await until(()=>remote.rpc('claim',identity).task)
  assert.equal(after.readOnly,true)
  remote.rpc('settle',{...identity,taskId:after.id,leaseId:after.leaseId,settlementId:randomUUID(),jobStatus:'completed',sessionId:'remote-reader',answer:'inspected'})
  const done=await until(()=>work.activityTeams().teams.find(t=>t.status==='completed'))
  assert.equal(done.tasks[0].verified,true);assert.equal(done.tasks[0].artifactApplyStatus,'applied')
  assert.equal(calls.length,2)
 }finally{await work.close();remote.close();await rm(dir,{recursive:true,force:true})}
})
