import {test} from 'node:test'
import assert from 'node:assert/strict'
import {mkdtemp,rm,writeFile,readFile} from 'node:fs/promises'
import {tmpdir} from 'node:os'
import {join} from 'node:path'
import {DatabaseSync} from 'node:sqlite'
import {setTimeout as delay} from 'node:timers/promises'
import {peerMail,peerTool,PEER_TOOLS} from '../src/product/peer-mail.mjs'
import {openProductWork} from '../src/product/work.mjs'
import {installPeerExtension,peerExtensionStatus} from '../src/product/install-peer.mjs'
test('peer identity, idempotent staged send, exact frozen delivery, reply limit and recovery',()=>{
 const db=new DatabaseSync(':memory:');db.exec('CREATE TABLE product_work(kind TEXT,id TEXT,body TEXT,PRIMARY KEY(kind,id))')
 const peer=peerMail(db),r={id:'r',sessionId:'s',agentIds:['a','b'],peerMailEnabled:true,nativeSessions:{a:'na',b:'nb'}}
 db.prepare('INSERT INTO product_work VALUES(?,?,?)').run('room',r.id,JSON.stringify(r))
 try{
  assert.throws(()=>peer.send('na',{agentId:'b',message:'not active'}))
  peer.begin(r,'a','run1','na',[])
  assert.throws(()=>peer.send('na',{agentId:'outside',message:'no'}))
  const first=peer.send('na',{agentId:'b',message:'first'})
  assert.equal(peer.send('na',{agentId:'b',message:'first'}).messageId,first.messageId)
  assert.equal(peer.snapshot(r,'b').length,0)
  peer.finish('na','run1',true,'reply-a')
  const snapshot=peer.snapshot(r,'b');assert.equal(snapshot.length,1)
  peer.begin(r,'b','run2','nb',snapshot)
  peer.begin(r,'a','run3','na',[])
  const late=peer.send('na',{agentId:'b',message:'late'})
  peer.finish('na','run3',true,'reply-a2')
  assert.ok(!peer.inbox('nb').messages.some(m=>m.id===late.messageId))
  const response=peer.send('nb',{agentId:'a',message:'reply',replyToMessageId:first.messageId})
  assert.equal(response.hopCount,1)
  peer.finish('nb','run2',true,'reply-b')
  assert.equal(peer.matching(r).find(m=>m.id===first.messageId).status,'delivered')
  assert.equal(peer.matching(r).find(m=>m.id===late.messageId).status,'queued')
  peer.begin(r,'a','run4','na',peer.snapshot(r,'a'))
  const second=peer.send('na',{agentId:'b',message:'second',replyToMessageId:response.messageId});peer.finish('na','run4',true,'reply-a3')
  peer.begin(r,'b','run5','nb',peer.snapshot(r,'b'))
  const third=peer.send('nb',{agentId:'a',message:'third',replyToMessageId:second.messageId});peer.finish('nb','run5',true,'reply-b2')
  peer.begin(r,'a','run6','na',peer.snapshot(r,'a'))
  assert.throws(()=>peer.send('na',{agentId:'b',message:'loop',replyToMessageId:third.messageId}))
  const uncertain=peer.send('na',{agentId:'b',message:'interrupted'})
  peer.recover();assert.equal(peer.matching(r).find(m=>m.id===uncertain.messageId).status,'needs_review')
 }finally{db.close()}
})
async function until(fn){for(let i=0;i<150;i++){const v=fn();if(v)return v;await delay(50)}throw Error('timeout')}
test('peer mail traverses genuine scheduled room turns without extra prompts (fixture Pi boundary)',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-peer-')),filename=join(dir,'product.sqlite')
 const agents=['a','b'].map(id=>({id,name:id,enabled:true,model:'m',providerId:'fixture'}));let n=0
 const pi={cwd:async()=>dir,catalog:async()=>({agents,models:[{id:'m',provider:'fixture'}]}),run:async o=>{
  const sessionId='native-'+(++n);await o.onSession(sessionId)
  assert.deepEqual(o.toolNames,PEER_TOOLS);assert.deepEqual(o.requiredTools,PEER_TOOLS)
  if(n===1)peerTool(filename,sessionId,'send',{agentId:'b',message:'inspect evidence'})
  if(n===2){assert.match(o.prompt,/inspect evidence/);assert.equal(peerTool(filename,sessionId,'inbox').messages.length,1)}
  return {sessionId,text:'reply '+n,tokens:1}
 }}
 const work=openProductWork(filename,pi)
 try{
  const r=await work.saveRoom({name:'peer',agentIds:['a','b'],rounds:1,peerMailEnabled:true})
  const j=(await work.submit(r.id,{input:'모두 말해'})).job
  await until(()=>work.getJob(j.id).status==='completed')
  assert.equal(n,2);const rows=work.state(r.id).peerMail
  assert.equal(rows.length,1);assert.equal(rows[0].status,'delivered');assert.equal(rows[0].deliveredViaMessageId,work.messages(r.id).at(-1).id)
  assert.throws(()=>peerTool(filename,'native-1','send',{agentId:'b',message:'outside turn'}))
  await assert.rejects(work.saveRoom({id:r.id,toolsEnabled:true}))
 }finally{await work.close();await rm(dir,{recursive:true,force:true})}
})
test('peer extension install is explicit and never overwrites modified user files',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-peer-install-'))
 try{assert.equal((await peerExtensionStatus(dir)).installed,false);assert.equal((await installPeerExtension(dir)).installed,true)
 const path=join(dir,'extensions','dominion-product-peer','index.js');await writeFile(path,'// user modification')
 assert.equal((await peerExtensionStatus(dir)).conflict,true);await assert.rejects(installPeerExtension(dir));assert.equal(await readFile(path,'utf8'),'// user modification')
 }finally{await rm(dir,{recursive:true,force:true})}
})
