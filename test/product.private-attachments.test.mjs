import {test} from 'node:test'
import assert from 'node:assert/strict'
import {mkdtemp,rm} from 'node:fs/promises'
import {tmpdir} from 'node:os'
import {join} from 'node:path'
import {randomUUID} from 'node:crypto'
import {openProductMemory} from '../src/product/memory.mjs'
import {openPrivateAttachments,decodeSource,extractPdf} from '../src/product/private-attachments.mjs'
test('private sources persist, verify native session scope and retain PDF extraction',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-private-')),file=join(dir,'db.sqlite'),id=randomUUID(),other=randomUUID(),sessions=new Set([id,other])
 const pi={call:async path=>{const sessionId=path.split('/')[3].split('?')[0];if(!sessions.has(sessionId))throw Object.assign(Error('missing'),{status:404});return {sessionId,info:{id:sessionId}}}}
 let count=0;const options={extract:async()=>{count++;return {text:'fixture extracted',pages:1}}};let db=openPrivateAttachments(file,pi,options)
 try{
  const text=Buffer.from('한글\r\nexact\n'),source=await db.upload({sessionId:id,name:'한글.txt',mimeType:'text/plain',data:text.toString('base64')})
  const pdf=await db.upload({sessionId:id,name:'file.pdf',mimeType:'application/pdf',data:Buffer.from('%PDF-fixture').toString('base64')})
  assert.deepEqual((await db.read(source.id)).data,text)
  await assert.rejects(db.prepare({sessionId:other,attachmentIds:[source.id]}),e=>e.status===400)
  const p=await db.prepare({sessionId:id,attachmentIds:[source.id,pdf.id]});assert.equal(p.texts[0].text,text.toString());assert.equal(p.texts[1].text,'fixture extracted');assert.equal(count,1)
  db.close();db=openPrivateAttachments(file,pi,options)
  assert.equal((await db.list(id)).length,2);assert.deepEqual((await db.read(source.id)).data,text)
  await db.prepare({sessionId:id,attachmentIds:[pdf.id]});assert.equal(count,1)
  const memory=openProductMemory(file);try{const hits=memory.searchDocuments('fixture',{sessionId:id});assert.equal(hits[0].sourceAttachmentIds[0],pdf.id);assert.equal(hits[0].sourceSha256,pdf.sha256);assert.equal(memory.searchDocuments('fixture',{sessionId:other}).length,0);assert.equal(memory.searchDocuments('fixture',{sessionId:id,partitionKey:'external'}).length,0)}finally{memory.close()}
  await assert.rejects(db.purge(id),e=>e.status===409);sessions.delete(id)
  await assert.rejects(db.read(source.id),e=>e.status===404);assert.equal((await db.purge(id)).removed,2);assert.equal(await db.read(source.id),null)
 }finally{db.close();await rm(dir,{recursive:true,force:true})}
})
test('private source signature and canonical base64 validation',()=>{
 assert.throws(()=>decodeSource({name:'bad.pdf',mimeType:'application/pdf',data:Buffer.from('text').toString('base64')}))
 assert.throws(()=>decodeSource({name:'bad.png',mimeType:'image/png',data:Buffer.from('text').toString('base64')}))
 assert.throws(()=>decodeSource({name:'bad.txt',data:'AB=='}))
 assert.equal(decodeSource({name:'raw.bin',data:Buffer.from([0,255]).toString('base64')}).sourceKind,'download')
})
test('real local PDF parser extracts a generated one-page PDF',async()=>{
 const stream='BT /F1 12 Tf 30 100 Td (DOMINION-PDF-ORACLE) Tj ET'
 const objects=['<< /Type /Catalog /Pages 2 0 R >>','<< /Type /Pages /Kids [3 0 R] /Count 1 >>','<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>','<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>','<< /Length '+Buffer.byteLength(stream)+' >>\nstream\n'+stream+'\nendstream']
 let pdf='%PDF-1.4\n';const offsets=[0]
 for(let i=0;i<objects.length;i++){offsets.push(Buffer.byteLength(pdf));pdf+=(i+1)+' 0 obj\n'+objects[i]+'\nendobj\n'}
 const xref=Buffer.byteLength(pdf);pdf+='xref\n0 6\n0000000000 65535 f \n'+offsets.slice(1).map(n=>String(n).padStart(10,'0')+' 00000 n \n').join('')+'trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n'+xref+'\n%%EOF\n'
 const result=await extractPdf(Buffer.from(pdf));assert.equal(result.pages,1);assert.ok(result.text.includes('DOMINION-PDF-ORACLE'))
})
