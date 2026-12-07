import {test} from 'node:test'
import assert from 'node:assert/strict'
import {mkdtemp,rm} from 'node:fs/promises'
import {tmpdir} from 'node:os'
import {join} from 'node:path'
import {setTimeout as delay} from 'node:timers/promises'
import {planSpeakers,modelPool} from '../src/product/room-routing.mjs'
import {translateText,translationConfig} from '../src/product/translation.mjs'
import {openProductWork} from '../src/product/work.mjs'
import {openChannels} from '../src/product/channels.mjs'
import {sendChannel,diagnoseChannel,channelCatalog} from '../src/product/channel-adapter.mjs'

const agents=Array.from({length:8},(_,i)=>({id:'a'+i,name:i===1?'샤르티아':i===2?'알베도':'agent'+i,systemPrompt:i===4?'설계 분석':'',providerId:'fixture',model:'fixture',enabled:true}))
const config={agentIds:agents.map(a=>a.id),routingMode:'discussion',rounds:1,maxTurns:0}
test('Pi-native room routing: explicit, Korean vocative, discussion cohort, quotes, round-robin and stable pool',()=>{
 assert.deepEqual(planSpeakers(config,'@a2 @a1',agents),['a2','a1'])
 assert.deepEqual(planSpeakers(config,'샤르티아야 분석해',agents),['a1'])
 assert.deepEqual(planSpeakers({...config,routingMode:'mentioned'},'> @a1\nhttps://example.org/@a2\n\x60@a3\x60',agents),[])
 assert.equal(planSpeakers(config,'설계 분석',agents).length,6)
 assert.equal(planSpeakers(config,'안녕',agents).length,2)
 assert.equal(planSpeakers(config,'모두 말해',agents).length,8)
 assert.deepEqual(planSpeakers({...config,routingMode:'round_robin',nextSpeakerIndex:3},'안녕',agents),['a3'])
 assert.throws(()=>planSpeakers(config,'안녕',agents,['not-member']))
 assert.deepEqual(modelPool(config,agents),[{providerId:'fixture',model:'fixture',reasoningEffort:undefined}])
})
// Fixture Pi API boundary: validates storage/dispatch only, not real SDK/model.
const makePi=()=>{let n=0;const calls=[];return {calls,cwd:async value=>value||'/fixture',catalog:async()=>({agents,models:[{provider:'fixture',id:'fixture'}]}),command:async()=>null,run:async o=>{const sessionId=o.sessionId||'native-'+(++n);calls.push({sessionId,prompt:o.prompt});await o.onSession(sessionId);return {sessionId,text:'real fixture reply '+calls.length,tokens:17,model:'fixture',providerId:'fixture'}}}}
async function until(fn){for(let i=0;i<100;i++){const v=fn();if(v)return v;await delay(50)}throw Error('wait timeout')}
test('product room durable admission, idempotency, bounded turns and real session attribution (fixture Pi boundary)',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-room-test-'));let work;const pi=makePi()
 try{
  work=openProductWork(join(dir,'product.sqlite'),pi)
  const room=await work.saveRoom({name:'시험',agentIds:['a1','a2'],rounds:3,maxTurns:2})
  const req={input:'모두 말해',clientMessageId:'nonce-1'}
  const admitted=await work.submit(room.id,req);const duplicate=await work.submit(room.id,req)
  assert.equal(duplicate.job.id,admitted.job.id)
  await assert.rejects(work.submit(room.id,{...req,input:'changed'}),e=>e.status===409)
  await until(()=>work.getJob(admitted.job.id).status==='completed')
  assert.equal(pi.calls.length,2);assert.equal(work.messages(room.id).length,3)
  assert.equal(work.messages(room.id)[1].agent_id,'a1')
  assert.equal(work.messages(room.id)[2].metadata.nativeSessionId,'native-2')
  assert.equal(work.state(room.id).usage.totalTokens,34)
  await work.close();work=openProductWork(join(dir,'product.sqlite'),pi,{dispatch:false})
  assert.equal(work.messages(room.id).length,3);assert.equal(work.getJob(admitted.job.id).status,'completed')
 }finally{await work?.close();await rm(dir,{recursive:true,force:true})}
})
test('scheduled job not dispatched early; cancelled queued job never reaches Pi',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-schedule-test-'));const pi=makePi();const work=openProductWork(join(dir,'product.sqlite'),pi)
 try{
  const job=await work.createJob({kind:'prompt',runAt:new Date(Date.now()+60000).toISOString(),input:{prompt:'future',toolsEnabled:false}})
  assert.equal(job.status,'queued');await delay(50);assert.equal(pi.calls.length,0)
  assert.equal(work.cancel(job.id).status,'cancelled')
  const immediate=await work.createJob({input:{prompt:'now',toolsEnabled:false}})
  await until(()=>work.getJob(immediate.id).status==='completed')
  assert.equal(pi.calls.length,1);assert.equal(work.getJob(immediate.id).result.text,'real fixture reply 1')
 }finally{await work.close();await rm(dir,{recursive:true,force:true})}
})
test('outbound adapter catalog and seven native wire contracts, no successful delivery without receipt',async()=>{
 const common={roomId:'r',channelId:'C1',chatId:'C2',homeserver:'https://matrix.example',site:'https://zulip.example',baseUrl:'https://mattermost.example',bridgeUrl:'http://127.0.0.1:8080',userId:'u',email:'u@example.com',phoneNumber:'+1',phoneNumberId:'p',graphVersion:'v23.0'}
 const replies={slack:{ok:true,ts:'1'},matrix:{event_id:'2'},whatsapp:{messages:[{id:'3'}]},line:{sentMessages:[{id:'4'}]},zulip:{id:5},mattermost:{id:'6'},signal:{timestamp:7}}
 const catalog=channelCatalog();assert.equal(catalog.filter(x=>x.available).length,9)
 for(const [kind,reply] of Object.entries(replies)){
  let seen;const fetcher=async(url,options)=>{seen={url,options};return new Response(JSON.stringify(reply))}
  assert.ok(await sendChannel({...common,kind},'fixture-secret','한글 테스트',{fetcher}))
  assert.ok(seen.options.body.includes('한글 테스트'));assert.equal(seen.options.redirect,'error')
  assert.equal((await diagnoseChannel({...common,kind},'fixture-secret',{fetcher})).verified,true)
  await assert.rejects(sendChannel({...common,kind},'fixture-secret','unknown receipt',{fetcher:async()=>new Response('{}')}),/메시지 ID 없음/)
 }
})
test('outbox durable delivery, activation cursor, unknown outcome never retried, token never public',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-channel-test-'));let channels
 try{
  const rows=[{id:'past',role:'assistant',content:'past',metadata:{nativeSessionId:'s'}}],room={id:'r',sessionId:'room-session'}
  const work={room:()=>room,messages:()=>rows}
  let calls=0
  channels=openChannels(join(dir,'product.sqlite'),work,{dispatch:false,fetcher:async()=>{calls++;return new Response(calls===1?'{"ok":true,"ts":"receipt"}':'{}')}})
  const c=channels.save({kind:'slack',name:'local fixture',roomId:'r',channelId:'C1',token:'fixture-secret',enabled:true,syncRoomMessages:true})
  assert.equal(c.credentialsPresent.token,true);assert.ok(!JSON.stringify(c).includes('fixture-secret'))
  await channels.flush();assert.equal(calls,0)
  rows.push({id:'m1',role:'assistant',content:'first',metadata:{nativeSessionId:'s'}},{id:'m2',role:'assistant',content:'uncertain',metadata:{nativeSessionId:'s'}})
  await channels.flush();assert.equal(calls,2)
  assert.equal(channels.list()[0].delivery.sent,1);assert.equal(channels.list()[0].delivery.needsReview,1)
  await channels.flush();assert.equal(calls,2)
  await channels.close();channels=openChannels(join(dir,'product.sqlite'),work,{dispatch:false,fetcher:async()=>{calls++;throw Error('duplicate')}})
  await channels.flush();assert.equal(calls,2)
 }finally{await channels?.close();await rm(dir,{recursive:true,force:true})}
})

test('room attachment ownership, text forwarding and native scope persistence',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-room-files-'));const pi=makePi();const work=openProductWork(join(dir,'product.sqlite'),pi)
 try{
  const r=await work.saveRoom({name:'A',agentIds:['a1'],rounds:1}),other=await work.saveRoom({name:'B',agentIds:['a2'],rounds:1})
  const file=work.uploadAttachment({roomId:r.id,name:'test.txt',mimeType:'text/plain',data:Buffer.from('actual attachment body').toString('base64')})
  await assert.rejects(work.submit(other.id,{input:'read',attachmentIds:[file.id]}),e=>e.status===400)
  const admitted=await work.submit(r.id,{input:'read',attachmentIds:[file.id]})
  await until(()=>work.getJob(admitted.job.id).status==='completed')
  assert.match(pi.calls[0].prompt,/actual attachment body/)
  assert.equal(work.messages(r.id)[0].metadata.attachments[0].id,file.id)
  const {openProductMemory}=await import('../src/product/memory.mjs');const memory=openProductMemory(join(dir,'product.sqlite'))
  try{const scope=memory.sessionScope(pi.calls[0].sessionId);assert.equal(scope.agentId,'a1');assert.equal(scope.partitionKey,JSON.stringify(['room',r.id]));memory.add({text:'local only'});assert.equal(memory.search('local',scope).length,0)}finally{memory.close()}
 }finally{await work.close();await rm(dir,{recursive:true,force:true})}
})

test('parallel read-only turns overlap while keeping committed roster order',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-parallel-'));const pi=makePi(),original=pi.run;let inflight=0,peak=0
 pi.run=async o=>{inflight++;peak=Math.max(peak,inflight);try{await delay(60);return await original(o)}finally{inflight--}}
 const work=openProductWork(join(dir,'product.sqlite'),pi)
 try{
  const room=await work.saveRoom({name:'parallel',agentIds:['a1','a2','a3'],rounds:1,executionMode:'parallel_readonly'})
  const job=(await work.submit(room.id,{input:'모두 말해'})).job
  await until(()=>work.getJob(job.id).status==='completed')
  assert.equal(peak,3);assert.deepEqual(work.messages(room.id).slice(1).map(x=>x.agent_id),['a1','a2','a3'])
  assert.equal(work.state(room.id).readerCursors.length,3)
  assert.ok(work.state(room.id).readerCursors.every(c=>c.readCursor===1))
  await assert.rejects(work.saveRoom({id:room.id,toolsEnabled:true}),e=>e.status===400)
 }finally{await work.close();await rm(dir,{recursive:true,force:true})}
})
test('grounded room learning rejects fabricated quotes and does not upgrade agent claims',async()=>{
 const {parseKnowledge}=await import('../src/product/room-learning.mjs')
 const batch=[{id:'u',role:'user',content:'프로젝트 이름은 도미니온입니다.'},{id:'a',role:'assistant',agent_id:'a1',content:'실험 결과는 아직 미검증입니다.'}]
 const raw=JSON.stringify({knowledge:[{type:'claim',text:batch[0].content,sourceMessageIds:['u'],evidenceQuotes:[batch[0].content]},{type:'conclusion',text:'실험 성공',sourceMessageIds:['a'],evidenceQuotes:['실험 결과는 아직 미검증입니다.']},{type:'claim',text:'없는 근거',sourceMessageIds:['x'],evidenceQuotes:['없는 근거']}]})
 const result=parseKnowledge(raw,batch,{roomId:'r',sessionId:'s'})
 assert.equal(result.records.length,2);assert.equal(result.records[0].verification,'owner_confirmed');assert.equal(result.records[1].verification,'debate');assert.equal(result.records[1].type,'claim');assert.equal(result.rejected,1)
})
test('Telegram activation skips existing history and queues only allowed new human messages before cursor',async()=>{
 const {pollBot}=await import('../src/product/channel-inbound.mjs')
 const c={kind:'telegram',chatId:'-100',allowedUserIds:['7'],mentionOnly:true};let state,received=[],phase=0
 const msg=(id,author=7,bot=false)=>({update_id:id,message:{message_id:id,from:{id:author,is_bot:bot,first_name:'User'},chat:{id:-100,type:'group'},text:'@testbot hello'}})
 const fetcher=async url=>{const method=url.split('/').at(-1);const result=method==='getMe'?{id:99,is_bot:true,username:'testbot'}:method==='getChat'?{id:-100}:phase===0?[msg(1)]:[msg(2),msg(3,8),msg(4,7,true)];return new Response(JSON.stringify({ok:true,result}))}
 const poll=()=>pollBot(c,'123:fixture',state,{fetcher,onMessage:async m=>{assert.equal(state.cursor,2);received.push(m)},onCursor:v=>{state=v}})
 await poll();assert.equal(state.cursor,2);assert.equal(received.length,0)
 phase++;await poll();assert.equal(received.length,1);assert.equal(received[0].messageId,'2');assert.equal(state.cursor,5)
 await poll();assert.equal(received.length,1)
})
test('Discord refuses unauthorized users and pages backlog before moving cursor',async()=>{
 const {pollBot}=await import('../src/product/channel-inbound.mjs')
 const c={kind:'discord',guildId:'100',channelId:'200',allowedUserIds:['7'],mentionOnly:true},identity={id:'99',username:'bot'}
 let state={identity,cursor:'1'},received=[]
 const m=(id,author='7')=>({id:String(id),channel_id:'200',author:{id:author,username:'user'},type:0,content:'hello',mentions:[{id:'99'}]})
 const fetcher=async url=>new Response(JSON.stringify(url.includes('after=')?Array.from({length:100},(_,i)=>m(102-i)): [m(2,'8'),m(1)]))
 await pollBot(c,'fixture',state,{fetcher,onMessage:m=>received.push(m.messageId),onCursor:v=>{state=v}})
 assert.equal(received.length,100);assert.equal(received[0],'3');assert.equal(received.at(-1),'102');assert.equal(state.cursor,'102')
})

test('Pi-native attachment storage restores persisted exact bytes and revokes reset room IDs',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-attachment-content-'));const pi=makePi();let work=openProductWork(join(dir,'product.sqlite'),pi,{dispatch:false})
 try{
  const room=await work.saveRoom({name:'file',agentIds:['a1']})
  const bytes=Buffer.from('한글\r\nexact\n'),file=work.uploadAttachment({roomId:room.id,name:'한글.txt',mimeType:'text/plain',data:bytes.toString('base64')})
  assert.deepEqual(work.readAttachment(file.id).data,bytes);assert.equal(work.readAttachment(file.id).sha256,file.sha256)
  await work.close();work=openProductWork(join(dir,'product.sqlite'),pi,{dispatch:false})
  assert.deepEqual(work.readAttachment(file.id).data,bytes)
  work.reset(room.id);assert.throws(()=>work.readAttachment(file.id),e=>e.status===404)
 }finally{await work.close();await rm(dir,{recursive:true,force:true})}
})
test('Pi-native translation wire contract validates text and combines upstream segments',async()=>{
 let calls=0;const fetcher=async(url,options)=>{calls++;assert.equal(url.hostname,'translate.googleapis.com');assert.equal(url.searchParams.get('q'),'hello');assert.equal(url.searchParams.get('tl'),'ko');assert.equal(options.redirect,'error');return new Response(JSON.stringify([[['안녕'],['하세요']]]))}
 assert.deepEqual(translationConfig(),{target:'ko',provider:'google'})
 assert.deepEqual(await translateText({text:' 123 '},{fetcher}),{text:'123'})
 assert.equal(calls,0);assert.deepEqual(await translateText({text:'hello'},{fetcher}),{text:'안녕하세요'})
 await assert.rejects(translateText({text:'hello',target:'bad?lang'},{fetcher}),e=>e.status===400)
 await assert.rejects(translateText({text:'hello'},{fetcher:async()=>new Response('{}')}),e=>e.status===502)
})
