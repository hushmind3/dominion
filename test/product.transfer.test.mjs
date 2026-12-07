import {test} from 'node:test'
import assert from 'node:assert/strict'
import {mkdtemp,rm,writeFile,mkdir,readFile} from 'node:fs/promises'
import {tmpdir} from 'node:os'
import {join} from 'node:path'
import {setTimeout as delay} from 'node:timers/promises'
import {pathDigest,recoveryCases,validateCases,pairedResult,validateFileCases,canaryEligible,canaryOutcome} from '../src/product/strategy-transfer.mjs'
import {openProductWork} from '../src/product/work.mjs'
import {nativeReceipts} from '../src/product/verification.mjs'
const profiles=['a','b'].map(id=>({id,name:id,enabled:true,providerId:'fixture',model:'m'}))
const fixtures=Array.from({length:10},(_,i)=>({prompt:'case '+i,expected:'expected '+i}))
const pair=(id,name,path,isError)=>[{role:'assistant',content:[{type:'toolCall',toolCallId:id,toolName:name,input:{path}}]},{role:'toolResult',toolCallId:id,toolName:name,isError}]
test('transfer requires exact path, explicit failed mutation, successful observation, recovery and independent verification',()=>{
 const dir='/fixture',j={id:'j',input:{workspaceDir:dir,agentId:'a'}},criteria=[{type:'file_equals',path:'out.txt',content:'done'}],verified={taskOutcome:'succeeded'}
 const evidence=nativeReceipts([...pair('f','edit','out.txt',true),...pair('r','read','out.txt',false),...pair('w','edit','out.txt',false)],dir)
 const result={sessionId:'s',evidence}
 assert.equal(recoveryCases(j,criteria,verified,result).length,1)
 assert.equal(recoveryCases(j,criteria,{taskOutcome:'failed'},result).length,0)
 assert.equal(recoveryCases(j,[{...criteria[0],path:'other.txt'}],verified,result).length,0)
 assert.equal(recoveryCases(j,criteria,verified,{...result,evidence:{...evidence,complete:false}}).length,0)
 assert.equal(pathDigest(dir,'../outside'),undefined)
})
test('paired exact oracle rejects duplicate cases and does not claim weak evidence as improvement',()=>{
 assert.throws(()=>validateCases([...fixtures.slice(0,9),fixtures[0]]))
 assert.equal(validateCases(fixtures).length,10)
 assert.equal(pairedResult(Array.from({length:10},()=>({control:false,treatment:true}))).verdict,'preliminary_support')
 assert.equal(pairedResult(Array.from({length:10},()=>({control:true,treatment:false}))).verdict,'regressed')
 assert.equal(pairedResult([{control:false,treatment:true}]).verdict,'inconclusive')
 assert.equal(pairedResult(Array.from({length:10},()=>({control:true,treatment:true}))).pValue,1)
})
async function until(fn){for(let i=0;i<240;i++){const x=fn();if(x)return x;await delay(50)}throw Error('timeout')}
test('verified recovery becomes scoped transfer, explicit approval and fresh paired Pi sessions (fixture boundary)',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-transfer-')),calls=[];let sequence=0
 const pi={cwd:async()=>dir,catalog:async()=>({agents:profiles,models:[{provider:'fixture',id:'m'}]}),run:async o=>{
  const sessionId='native-'+(++sequence);await o.onSession(sessionId);calls.push(o)
  if(o.prompt.includes('case ')){const i=Number(o.prompt.match(/case (\d+)/)[1]);assert.equal(o.toolsEnabled,false);assert.ok(!o.prompt.includes('expected '));return {sessionId,text:o.prompt.includes('참고 전략:')?'expected '+i:'wrong',tokens:2,calls:1,model:'m',providerId:'fixture',evidence:{complete:true,receipts:[]}}}
  await writeFile(join(dir,'out.txt'),'done')
  return {sessionId,text:'done',tokens:3,model:'m',providerId:'fixture',evidence:nativeReceipts([...pair('f','edit','out.txt',true),...pair('r','read','out.txt',false),...pair('w','edit','out.txt',false)],dir)}
 }}
 let work=openProductWork(join(dir,'product.sqlite'),pi)
 try{
  const run=async agentId=>{const j=await work.createJob({input:{prompt:'write file',agentId,successCriteria:[{type:'file_equals',path:'out.txt',content:'done'}]}});return until(()=>{const x=work.getJob(j.id);return x.status==='completed'&&x})}
  await run('a');const p=work.transfer().principles[0];assert.equal(p.supportingCases.length,1)
  await run('b');assert.ok(!calls.at(-1).prompt.includes('전이 원리'))
  const rule=await work.setTransfer({principleId:p.id,agentId:'b',action:'approve'})
  const applied=await run('b');assert.deepEqual(applied.appliedTransferIds,[rule.id]);assert.ok(calls.at(-1).prompt.includes('전이 원리'));assert.equal(work.transfer().usages.length,1)
  const experiment=await work.enqueueExperiment({principleId:p.id,agentId:'b',cases:fixtures,confirm:true})
  const done=await until(()=>{const j=work.getJob(experiment.id);return j.status==='completed'&&j})
  assert.equal(done.trials.length,20);assert.equal(new Set(done.trials.map(t=>t.sessionId)).size,20);assert.equal(done.result.verdict,'preliminary_support');assert.equal(done.result.treatmentSuccess,10)
  assert.equal(work.transfer().principles[0].experimentEvidenceGrade,'E2_text_only')
  await work.setTransfer({principleId:p.id,agentId:'b',action:'revoke'})
  await run('b');assert.ok(!calls.at(-1).prompt.includes('전이 원리'))
  await work.close();work=openProductWork(join(dir,'product.sqlite'),pi,{dispatch:false})
  assert.equal(work.transfer().experiments[0].result.treatmentSuccess,10);assert.equal(work.transfer().rules[0].status,'revoked')
 }finally{await work.close();await rm(dir,{recursive:true,force:true})}
})

test('file fixture validation and scoped automatic strategy thresholds',()=>{
 const fixtures=Array.from({length:10},(_,i)=>({prompt:'case '+i,initial:'before '+i,expected:'after '+i+'\n'}))
 assert.equal(validateFileCases(fixtures)[0].expected,'after 0\n')
 assert.throws(()=>validateFileCases(fixtures.map(x=>({...x,initial:x.expected}))))
 const eligible={...pairedResult(Array.from({length:10},()=>({control:false,treatment:true}))),scope:'owner-supplied-file-fixtures'}
 assert.equal(canaryEligible(eligible),true);assert.equal(canaryEligible({...eligible,scope:'owner-supplied-text-cases'}),false)
 assert.equal(canaryOutcome({status:'active',autoPromotion:true,canarySuccesses:2},true).promotionPhase,'promoted')
 assert.equal(canaryOutcome({status:'active',autoPromotion:true},false).status,'needs_review')
})
test('separate file fixtures use real file oracle and gate auto canary (fixture Pi boundary)',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-file-eval-')),workspace=join(dir,'workspace'),root=join(dir,'eval')
 await mkdir(workspace);await mkdir(root)
 let seq=0;const dirs=new Set(),calls=[]
 const pi={cwd:async d=>d||workspace,catalog:async()=>({agents:profiles,models:[{provider:'fixture',id:'m'}]}),run:async o=>{
  calls.push(o);const sessionId='file-native-'+(++seq);await o.onSession(sessionId)
  if(o.dir!==workspace){
   assert.equal(o.strictTools,true);assert.ok(!dirs.has(o.dir));dirs.add(o.dir)
   const i=Number(o.prompt.match(/fixture case (\d+)/)[1]);assert.equal(await readFile(join(o.dir,'fixture.txt'),'utf8'),'initial '+i)
   assert.ok(!o.prompt.includes('expected '+i))
   await writeFile(join(o.dir,'fixture.txt'),o.prompt.includes('참고 전략:')?'expected '+i:'wrong')
   return {sessionId,text:'always same text',tokens:2,calls:1,model:'m',providerId:'fixture',evidence:nativeReceipts(pair('w','write','fixture.txt',false),o.dir)}
  }
  await writeFile(join(workspace,'out.txt'),'done')
  return {sessionId,text:'done',tokens:3,calls:1,model:'m',providerId:'fixture',evidence:nativeReceipts([...pair('f','edit','out.txt',true),...pair('r','read','out.txt',false),...pair('w','edit','out.txt',false)],workspace)}
 }}
 const work=openProductWork(join(dir,'db.sqlite'),pi,{fileExperimentRoot:root})
 try{
  const run=async(agentId,content='done')=>{await writeFile(join(workspace,'out.txt'),'before '+seq);const j=await work.createJob({input:{prompt:'write file',agentId,thinking:false,successCriteria:[{type:'file_equals',path:'out.txt',content}]}});return until(()=>{const x=work.getJob(j.id);return ['completed','failed'].includes(x.status)&&x})}
  await run('a');const p=work.transfer().principles[0]
  const cases=Array.from({length:10},(_,i)=>({prompt:'fixture case '+i,initial:'initial '+i,expected:'expected '+i}))
  await assert.rejects(work.enqueueExperiment({principleId:p.id,agentId:'b',mode:'file',cases,confirm:true}))
  const exp=await work.enqueueExperiment({principleId:p.id,agentId:'b',mode:'file',cases,confirm:true,confirmFileIsolation:true,autoPromote:true})
  const done=await until(()=>{const j=work.getJob(exp.id);return ['completed','needs_review'].includes(j.status)&&j})
  assert.equal(done.status,'completed',done.error);assert.equal(dirs.size,20);assert.equal(done.result.treatmentSuccess,10);assert.equal(done.result.controlSuccess,0)
  assert.equal(done.result.promotionStatus,'canary');assert.equal(work.transfer().rules[0].promotionPhase,'canary')
  for(let i=0;i<3;i++)assert.equal((await run('b')).appliedTransferIds.length,1)
  assert.equal(work.transfer().rules[0].promotionPhase,'promoted')
  await run('b','not done');assert.equal(work.transfer().rules[0].status,'needs_review')
  assert.equal((await run('b')).appliedTransferIds.length,0)
 }finally{await work.close();await rm(dir,{recursive:true,force:true})}
})
