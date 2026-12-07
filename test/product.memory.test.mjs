import {test} from 'node:test'
import assert from 'node:assert/strict'
import {mkdtemp,rm,readFile,writeFile} from 'node:fs/promises'
import {tmpdir} from 'node:os'
import {join} from 'node:path'
import {openProductMemory,visible,retrievalEligible} from '../src/product/memory.mjs'
import {installMemoryExtension,memoryExtensionStatus} from '../src/product/install-memory.mjs'
import {productMiddleware} from '../src/product/http.mjs'
import {createServer,request} from 'node:http'
import {once} from 'node:events'
test('Pi-native owner correction contract: atomic supersession, source invalidation, persistent history',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-product-test-'));let db
 try{
  const path=join(dir,'memory.sqlite');db=openProductMemory(path)
  const before=db.add({text:'Python',scope:'agent',agentId:'a'});const after=db.revise(before.id,{text:'TypeScript'})
  assert.equal(after.verification,'owner_corrected');assert.equal(after.scope,'agent');assert.deepEqual(after.sourceMessageIds,[]);assert.equal(after.evidenceQuote,null)
  assert.equal(db.list().find(r=>r.id===before.id).status,'superseded')
  assert.equal(db.search('Python',{agentId:'a'}).length,0);assert.equal(db.search('TypeScript',{agentId:'b'}).length,0)
  assert.throws(()=>db.revise(before.id,{text:'duplicate'}),e=>e.status===409)
  db.close();db=openProductMemory(path)
  assert.equal(db.search('TypeScript',{agentId:'a'})[0].id,after.id)
  assert.equal(db.transitions(after.id).events[0].before.text,'Python');assert.equal(db.transitions(before.id).events[0].after.text,'TypeScript')
  db.remove(after.id);assert.equal(db.list().length,0)
 }finally{db?.close();await rm(dir,{recursive:true,force:true})}
})
test('scope isolation, Korean search, expiration and explicit sharing',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-product-scope-'));const db=openProductMemory(join(dir,'db.sqlite'))
 try{
  db.add({text:'한국어 검색 테스트',scope:'shared'});db.add({text:'한국어 비공개',scope:'session',sessionId:'s1'})
  assert.equal(db.search('한국어',{sessionId:'s1'}).length,2);assert.equal(db.search('한국어',{sessionId:'s2'}).length,1)
  assert.equal(db.search('한국어',{partitionKey:'other'}).length,0)
  assert.equal(retrievalEligible({expiresAt:'invalid'}),false);assert.equal(retrievalEligible({status:'draft'}),false);assert.equal(visible({scope:'global',status:'active'},{partitionKey:'other'}),true)
 }finally{db.close();await rm(dir,{recursive:true,force:true})}
})
test('local extension installation preserves modified files',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-product-extension-'))
 try{
  assert.deepEqual(await memoryExtensionStatus(dir),{installed:false,conflict:false})
  assert.equal((await installMemoryExtension(dir)).installed,true)
  const path=join(dir,'extensions','dominion-product-memory','index.js');const original=await readFile(path)
  assert.equal((await installMemoryExtension(dir)).installed,true)
  await writeFile(path,'// user customized')
  await assert.rejects(installMemoryExtension(dir),e=>e.status===409)
  assert.equal(await readFile(path,'utf8'),'// user customized');assert.ok(original.length>0)
 }finally{await rm(dir,{recursive:true,force:true})}
})
test('product HTTP serves actual CRUD and rejects untrusted origin',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-product-http-'))
 const handler=productMiddleware(dir),server=createServer((req,res)=>handler(req,res,()=>{res.statusCode=404;res.end()}))
 try{
  server.listen(0,'127.0.0.1');await once(server,'listening');const url='http://127.0.0.1:'+server.address().port
  const call=(path,method='GET',body,origin='http://127.0.0.1:4322')=>new Promise((resolve,reject)=>{const req=request(url+'/product-api'+path,{method,headers:{host:'127.0.0.1:4322',origin,'content-type':'application/json'}},res=>{const chunks=[];res.on('data',x=>chunks.push(x));res.on('end',()=>resolve({status:res.statusCode,json:async()=>JSON.parse(Buffer.concat(chunks).toString())}));res.on('error',reject)});req.on('error',reject);req.end(body?JSON.stringify(body):undefined)})
  const denied=await call('/memories','POST',{text:'foreign'},'https://example.org');assert.equal(denied.status,403)
  const created=await call('/memories','POST',{text:'owner fact'});assert.equal(created.status,201);const row=await created.json()
  assert.equal((await (await call('/memories')).json())[0].text,'owner fact')
  const corrected=await (await call('/memory/revise/'+row.id,'POST',{text:'corrected'})).json();assert.equal(corrected.text,'corrected')
  assert.equal((await (await call('/memory/transitions/'+row.id)).json()).events.length,1)
  assert.equal((await call('/memories/'+corrected.id,'DELETE')).status,200)
  assert.deepEqual(await (await call('/memories')).json(),[])
 }finally{server.closeAllConnections();await new Promise(r=>server.close(r));await rm(dir,{recursive:true,force:true})}
})
