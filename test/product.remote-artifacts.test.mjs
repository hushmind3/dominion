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
  assert.deepEqual(validateArtifactPaths(['a','b'],false),['a','b'])
  for(const paths of [['a','A'],['a','a/b'],Array.from({length:9},(_,i)=>'f'+i)])assert.throws(()=>validateArtifactPaths(paths,false))
 }finally{await rm(dir,{recursive:true,force:true})}
})
async function until(fn){for(let i=0;i<240;i++){const x=fn();if(x)return x;await delay(50)}throw Error('timeout')}
test('remote Writer receipt gates dependent tasks until approved exact local merge',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-artifact-team-')),remote=openRemote(join(dir,'db.sqlite'))
 const identity={workerId:'worker-b',workerEpoch:randomUUID()},agent='global:writer'
 remote.rpc('register',{...identity,agents:[agent],allowWrites:true})
 await writeFile(join(dir,'out.txt'),'old')
 const calls=[]
 const pi={cwd:async()=>dir,catalog:async()=>({agents:[{id:'lead',name:'Lead',enabled:true}],models:[]}),run:async o=>{calls.push(o);await o.onSession(o.sessionId||'native-lead');return {sessionId:o.sessionId||'native-lead',text:calls.length===1?JSON.stringify({tasks:[{id:'writer',agentId:agent,prompt:'write',readOnly:false,dependsOn:[],artifactPaths:['out.txt','extra.txt'],successCriteria:[{type:'file_equals',path:'out.txt',content:'new'},{type:'file_changed',path:'extra.txt'},{type:'file_equals',path:'extra.txt',content:'extra'}]},{id:'after',agentId:agent,prompt:'inspect',readOnly:true,dependsOn:['writer']}]}):'summary',tokens:1}}}
 const work=openProductWork(join(dir,'db.sqlite'),pi,{remote})
 try{
  await work.startTeam({prompt:'goal',leadAgentId:'lead',workerAgentIds:[agent],remoteWorkerId:'worker-b',remoteWrites:true})
  const team=await until(()=>work.activityTeams().teams.find(t=>t.status==='awaiting_approval'))
  work.teamControl(team.id,'resume')
  const claim=await until(()=>remote.rpc('claim',identity).task)
  assert.equal(claim.readOnly,false);assert.equal(claim.artifactBases[0].expectedSha256,sha256('old'))
  const report={...identity,taskId:claim.id,leaseId:claim.leaseId,settlementId:randomUUID(),jobStatus:'completed',sessionId:'remote-writer',answer:'done'}
  assert.throws(()=>remote.rpc('settle',{...report,artifacts:[{path:'out.txt',content:'new',sha256:'invalid'}]}))
  remote.rpc('settle',{...report,artifacts:[{path:'out.txt',content:'new',sha256:sha256('new')},{path:'extra.txt',content:'extra',sha256:sha256('extra')}]})
  await until(()=>work.activityTeams().teams.find(t=>t.status==='awaiting_artifacts'))
  assert.equal(await readFile(join(dir,'out.txt'),'utf8'),'old')
  assert.equal(remote.rpc('claim',identity).task,null)
  const preview=work.reviewRemoteArtifact(team.id,claim.id)
  assert.throws(()=>work.decideRemoteArtifact(team.id,claim.id,{approved:true,reviewDigest:'bad'}))
  assert.equal(work.decideRemoteArtifact(team.id,claim.id,{approved:true,reviewDigest:preview.reviewDigest}).status,'applied')
  assert.equal(await readFile(join(dir,'out.txt'),'utf8'),'new')
  assert.equal(await readFile(join(dir,'extra.txt'),'utf8'),'extra')
  const after=await until(()=>remote.rpc('claim',identity).task)
  assert.equal(after.readOnly,true)
  remote.rpc('settle',{...identity,taskId:after.id,leaseId:after.leaseId,settlementId:randomUUID(),jobStatus:'completed',sessionId:'remote-reader',answer:'inspected'})
  const done=await until(()=>work.activityTeams().teams.find(t=>t.status==='completed'))
  assert.equal(done.tasks[0].verified,true);assert.equal(done.tasks[0].artifactApplyStatus,'applied')
  assert.equal(calls.length,2)
 }finally{await work.close();remote.close();await rm(dir,{recursive:true,force:true})}
})

test('multi-file preview rejects any stale target before changing other files',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-artifact-multi-'))
 try{
  await writeFile(join(dir,'a'),'old-a');await writeFile(join(dir,'b'),'old-b')
  const task={id:'multi',teamId:'team',artifactBases:artifactBaseline(dir,['a','b','c']),artifacts:['a','b','c'].map(path=>({path,content:'new-'+path,sha256:sha256('new-'+path)}))}
  const review=artifactReview(dir,task);assert.equal(review.files.length,3)
  await writeFile(join(dir,'b'),'conflict')
  assert.throws(()=>applyArtifact(dir,task,review.reviewDigest))
  assert.equal(await readFile(join(dir,'a'),'utf8'),'old-a')
  await assert.rejects(readFile(join(dir,'c')))
  await writeFile(join(dir,'b'),'old-b')
  assert.equal(applyArtifact(dir,task,review.reviewDigest).files.length,3)
  for(const path of ['a','b','c'])assert.equal(await readFile(join(dir,path),'utf8'),'new-'+path)
 }finally{await rm(dir,{recursive:true,force:true})}
})
