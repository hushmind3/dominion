import {test} from 'node:test'
import assert from 'node:assert/strict'
import {mkdtemp,rm} from 'node:fs/promises'
import {tmpdir} from 'node:os'
import {join} from 'node:path'
import {openProductWork} from '../src/product/work.mjs'
import {openProductMemory} from '../src/product/memory.mjs'
import {setTimeout as delay} from 'node:timers/promises'
test('group PDF extraction, scoped memory, later native prompt recall, reset exclusion',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-doc-')),filename=join(dir,'product.sqlite')
 const calls=[],agent={id:'a',name:'Agent',enabled:true,providerId:'fixture',model:'m'}
 const pi={cwd:async()=>dir,catalog:async()=>({agents:[agent],models:[{provider:'fixture',id:'m'}]}),run:async o=>{calls.push(o);const sessionId=o.sessionId||'native-room';await o.onSession(sessionId);return {sessionId,text:'answer',tokens:1,calls:1,providerId:'fixture',model:'m',evidence:{complete:true,receipts:[]}}}}
 let extractions=0;const work=openProductWork(filename,pi,{pdfExtractor:async()=>{extractions++;return {text:'독립문서 식별정보 '+ '가'.repeat(1650),pages:1}}})
 try{
  const room=await work.saveRoom({name:'pdf room',agentIds:['a'],rounds:1})
  const other=await work.saveRoom({name:'other room',agentIds:['a'],rounds:1})
  const file=work.uploadAttachment({roomId:room.id,name:'source.pdf',mimeType:'application/pdf',data:Buffer.from('%PDF-fixture').toString('base64')})
  const finish=async job=>{for(let i=0;i<200;i++){const j=work.getJob(job.id);if(['completed','failed','needs_review'].includes(j.status)){assert.equal(j.status,'completed',j.error);return}await delay(20)}throw Error('timeout')}
  const first=await work.submit(room.id,{input:'읽어 주세요',attachmentIds:[file.id],agentIds:['a']});await finish(first.job)
  assert.equal(extractions,1);assert.ok(calls[0].prompt.includes('독립문서'))
  const scope={partitionKey:JSON.stringify(['room',room.id]),sessionId:work.room(room.id).nativeSessions.a}
  let memory=openProductMemory(filename)
  try{const hits=memory.searchDocuments('독립문서',scope);assert.equal(hits[0].sourceAttachmentIds[0],file.id);assert.equal(hits[0].sourceSha256,file.sha256);assert.equal(memory.searchDocuments('독립문서',{sessionId:scope.sessionId}).length,0);assert.equal(memory.searchDocuments('독립문서',{partitionKey:JSON.stringify(['room',other.id]),sessionId:scope.sessionId}).length,0)}finally{memory.close()}
  const next=await work.submit(room.id,{input:'독립문서 정보',agentIds:['a']});await finish(next.job);assert.ok(calls.at(-1).prompt.includes('이 방의 문서 발췌'));assert.equal(extractions,1)
  work.reset(room.id);memory=openProductMemory(filename);try{assert.equal(memory.searchDocuments('독립문서',scope).length,0)}finally{memory.close()}
 }finally{await work.close();await rm(dir,{recursive:true,force:true})}
})
