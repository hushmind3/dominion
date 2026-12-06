import {DatabaseSync} from 'node:sqlite'
import {randomUUID,randomBytes,createCipheriv,createDecipheriv,createHash} from 'node:crypto'
import {mkdirSync,readFileSync,writeFileSync,lstatSync} from 'node:fs'
import {dirname,join} from 'node:path'
import {bidirectional,pollBot,userIds} from './channel-inbound.mjs'
import {supports,required,channelCatalog,validateChannel,sendChannel,diagnoseChannel,chunkLimit} from './channel-adapter.mjs'
const fail=(status,message)=>{throw Object.assign(Error(message),{status})}
const now=()=>new Date().toISOString()
function vaultKey(dir){
 const path=join(dir,'dominion-channel.key')
 try{writeFileSync(path,randomBytes(32),{flag:'wx',mode:0o600})}catch(e){if(e.code!=='EEXIST')throw e}
 const st=lstatSync(path);if(!st.isFile()||st.isSymbolicLink())throw Error('Invalid channel vault key')
 const key=readFileSync(path);if(key.length!==32)throw Error('Invalid channel vault key length');return key
}
const seal=(key,token,id)=>{const iv=randomBytes(12),cipher=createCipheriv('aes-256-gcm',key,iv);cipher.setAAD(Buffer.from(id));const body=Buffer.concat([cipher.update(token,'utf8'),cipher.final()]);return Buffer.concat([iv,cipher.getAuthTag(),body]).toString('base64')}
const unseal=(key,encoded,id)=>{if(!encoded)return '';const b=Buffer.from(encoded,'base64'),cipher=createDecipheriv('aes-256-gcm',key,b.subarray(0,12));cipher.setAAD(Buffer.from(id));cipher.setAuthTag(b.subarray(12,28));return Buffer.concat([cipher.update(b.subarray(28)),cipher.final()]).toString('utf8')}
export function openChannels(filename,work,{dispatch=true,fetcher=fetch}={}){
 mkdirSync(dirname(filename),{recursive:true,mode:0o700})
 const key=vaultKey(dirname(filename)),db=new DatabaseSync(filename)
 db.exec('PRAGMA journal_mode=WAL; PRAGMA busy_timeout=5000; CREATE TABLE IF NOT EXISTS product_channels(id TEXT PRIMARY KEY,body TEXT NOT NULL,secret TEXT); CREATE TABLE IF NOT EXISTS product_outbox(id TEXT PRIMARY KEY,binding_id TEXT NOT NULL,body TEXT NOT NULL); CREATE INDEX IF NOT EXISTS product_outbox_binding ON product_outbox(binding_id); CREATE TABLE IF NOT EXISTS product_channel_runtime(id TEXT PRIMARY KEY,body TEXT NOT NULL);')
 const runtime=id=>{const r=db.prepare('SELECT body FROM product_channel_runtime WHERE id=?').get(id);return r?JSON.parse(r.body):null}
 const saveRuntime=(id,v)=>db.prepare('INSERT INTO product_channel_runtime VALUES(?,?) ON CONFLICT(id) DO UPDATE SET body=excluded.body').run(id,JSON.stringify(v))
 const rows=()=>db.prepare('SELECT * FROM product_channels ORDER BY rowid').all()
 const get=id=>db.prepare('SELECT * FROM product_channels WHERE id=?').get(id)
 const outbox=id=>db.prepare('SELECT body FROM product_outbox WHERE binding_id=? ORDER BY rowid').all(id).map(x=>JSON.parse(x.body))
 const saveRow=(c,secret)=>db.prepare('INSERT INTO product_channels VALUES(?,?,?) ON CONFLICT(id) DO UPDATE SET body=excluded.body,secret=excluded.secret').run(c.id,JSON.stringify(c),secret)
 const put=o=>db.prepare('INSERT INTO product_outbox VALUES(?,?,?) ON CONFLICT(id) DO UPDATE SET body=excluded.body').run(o.id,o.bindingId,JSON.stringify(o))
 const tx=fn=>{db.exec('BEGIN IMMEDIATE');try{const out=fn();db.exec('COMMIT');return out}catch(e){db.exec('ROLLBACK');throw e}}
 function present(row){
  const c=JSON.parse(row.body),secret=!!row.secret,missing=validateChannel(c,secret?'present':''),out=outbox(c.id)
  const {cursor,revision,...publicConfig}=c
  return {...publicConfig,revision,credentialsPresent:{token:secret},configured:!missing.length,missing,status:!c.enabled?'disabled':missing.length?'not_started':bidirectional(c.kind)?runtime(c.id)?.revision===c.revision?runtime(c.id).error?'error':'connected':'starting':!c.syncRoomMessages?'sync_disabled':'outbound_ready',runtimeError:runtime(c.id)?.revision===c.revision?runtime(c.id)?.error:undefined,delivery:{pending:out.filter(x=>x.status==='pending').length,sending:out.filter(x=>x.status==='sending').length,sent:out.filter(x=>x.status==='sent').length,needsReview:out.filter(x=>x.status==='needs_review').length,lastError:out.find(x=>x.status==='needs_review')?.error}}
 }
 function save(body){
  const previous=body.id?get(body.id):null
  if(body.id&&!previous)fail(404,'연결을 찾을 수 없습니다.')
  const old=previous?JSON.parse(previous.body):{},kind=body.kind||old.kind
  if(!supports(kind)||old.kind&&kind!==old.kind)fail(400,'지원하는 메신저의 새 연결로 등록하세요.')
  const id=old.id||randomUUID(),c={...old,id,kind,driver:'dominion-'+kind}
  for(const k of ['name','roomId','topic',...required(kind)])if(body[k]!==undefined){if(typeof body[k]!=='string'||body[k].length>4000)fail(400,k+' 문자열 오류');c[k]=body[k].trim()}
  for(const k of ['enabled','syncRoomMessages'])if(body[k]!==undefined){if(typeof body[k]!=='boolean')fail(400,k+' 불리언 오류');c[k]=body[k]}
  if(bidirectional(kind)){if(body.allowedUserIds!==undefined)c.allowedUserIds=userIds(body.allowedUserIds);if(c.allowedUserIds?.some(x=>!/^\d{1,20}$/.test(x)))fail(400,'허용 사용자 ID 형식 오류');if(body.mentionOnly!==undefined&&typeof body.mentionOnly!=='boolean')fail(400,'멘션 설정 오류');c.mentionOnly=body.mentionOnly??old.mentionOnly??true;c.roomPolicy=body.roomPolicy??old.roomPolicy??'all_or_named';if(!['all_or_named','named_only','round_robin'].includes(c.roomPolicy))fail(400,'방 라우팅 설정 오류')}
  c.name=c.name||kind;c.enabled=c.enabled??false;c.syncRoomMessages=c.syncRoomMessages??false;c.toolsEnabled=false
  let token=previous?unseal(key,previous.secret,id):''
  if(body.token!==undefined&&typeof body.token!=='string')fail(400,'토큰 형식 오류')
  if(body.token?.trim())token=body.token.trim()
  if(token.length>8192)fail(400,'토큰 길이 제한')
  if(c.enabled&&kind==='telegram'&&token&&rows().some(row=>row.id!==id&&JSON.parse(row.body).kind==='telegram'&&JSON.parse(row.body).enabled&&unseal(key,row.secret,row.id)===token))fail(409,'Telegram 봇 하나당 활성 연결 한 개만 허용합니다.')
  const missing=validateChannel(c,token)
  if(c.enabled&&missing.length)fail(400,'필수 설정: '+missing.join(', '))
  let room
  if(c.roomId)room=work.room(c.roomId)
  // New or edited destinations start at the current end; no retroactive sends.
  // Retain the exact prior cursor for an unchanged configuration.
  const changed=!previous||['roomId','kind','enabled','syncRoomMessages','topic','allowedUserIds','mentionOnly','roomPolicy',...required(kind)].some(k=>JSON.stringify(old[k])!==JSON.stringify(c[k]))||!!body.token?.trim()
  if(changed){c.revision=randomUUID();c.cursor=room?work.messages(room.id).at(-1)?.id||null:null;c.sessionId=room?.sessionId}
  c.updatedAt=now();c.createdAt=old.createdAt||c.updatedAt
  tx(()=>{if(changed&&previous)for(const o of outbox(id).filter(o=>o.status==='pending'))put({...o,status:'cancelled',finishedAt:now()});saveRow(c,token?seal(key,token,id):null)})
  return present(get(id))
 }
 function remove(id){if(!get(id))fail(404,'연결을 찾을 수 없습니다.');tx(()=>{db.prepare('DELETE FROM product_channels WHERE id=?').run(id);for(const o of outbox(id).filter(o=>o.status==='pending'))put({...o,status:'cancelled',finishedAt:now()})});return {ok:true}}
 async function diagnose(id){const row=get(id);if(!row)fail(404,'연결을 찾을 수 없습니다.');return diagnoseChannel(JSON.parse(row.body),unseal(key,row.secret,id),{fetcher})}
 let closing=false,flushing=false,polling=false,timer,pollTimer
 if(dispatch)tx(()=>{for(const row of db.prepare('SELECT body FROM product_outbox').all()){const o=JSON.parse(row.body);if(o.status==='sending')put({...o,status:'needs_review',error:'전송 중 종료: 실제 전송 여부 확인 필요',finishedAt:now()})}})
 async function flush(){
  if(closing||flushing)return
  flushing=true
  try{
   for(const record of rows()){
    if(closing)break
    const c=JSON.parse(record.body)
    if(!c.enabled||!c.syncRoomMessages&&!bidirectional(c.kind)||validateChannel(c,record.secret?'present':'').length)continue
    let r,messages
    try{r=work.room(c.roomId);messages=work.messages(c.roomId)}catch{continue}
    if(c.sessionId!==r.sessionId){saveRow({...c,sessionId:r.sessionId,cursor:messages.at(-1)?.id||null},record.secret);continue}
    const start=c.cursor?messages.findIndex(m=>m.id===c.cursor)+1:0
    if(c.cursor&&start===0){saveRow({...c,cursor:messages.at(-1)?.id||null},record.secret);continue}
    for(const m of messages.slice(start,start+12)){
     const live=get(c.id);if(!live||JSON.parse(live.body).revision!==c.revision||closing)break
     const source=messages.find(x=>x.id===m.metadata?.replyToMessageId)
     const owner=m.role==='user'&&m.metadata?.authorKind==='owner'&&m.metadata?.origin?.channelBindingId!==c.id
     const reply=m.role==='assistant'&&m.metadata?.nativeSessionId&&typeof m.content==='string'&&m.content.trim()
     if((owner&&c.syncRoomMessages)||(reply&&(c.syncRoomMessages||source?.metadata?.origin?.channelBindingId===c.id))){
      const label=m.metadata?.speakerName||m.metadata?.origin?.authorName||m.agent_id||'방 주인',all='['+label+']\n'+m.content,limit=Math.min(4000,chunkLimit(c.kind)),parts=[]
      let part='';for(const ch of all.replaceAll('@','＠')){if(part.length+ch.length>limit&&part){parts.push(part);part=''}part+=ch}if(part)parts.push(part)
      if(parts.length>20){const id=createHash('sha256').update(c.id+c.revision+m.id+'oversize').digest('hex');put({id,bindingId:c.id,revision:c.revision,messageId:m.id,status:'needs_review',error:'20개 조각 초과: 전송하지 않았습니다.'})}
      else for(let i=0;i<parts.length;i++){
       const current=get(c.id);if(!current||JSON.parse(current.body).revision!==c.revision||closing)break
       const id=createHash('sha256').update(JSON.stringify([c.id,c.revision,m.id,i])).digest('hex')
       let o=db.prepare('SELECT body FROM product_outbox WHERE id=?').get(id);o=o?JSON.parse(o.body):{id,bindingId:c.id,revision:c.revision,messageId:m.id,partIndex:i,status:'pending'}
       if(o.status==='sent')continue
       if(['needs_review','sending','cancelled'].includes(o.status))break
       put({...o,status:'sending',startedAt:now()})
       try{const remoteMessageId=await sendChannel(c,unseal(key,current.secret,c.id),parts[i],{fetcher,transactionId:id});put({...o,status:'sent',remoteMessageId,finishedAt:now()})}
       catch(e){put({...o,status:'needs_review',error:String(e.message||e),finishedAt:now()});break}
      }
     }
     const current=get(c.id);if(!current||JSON.parse(current.body).revision!==c.revision)break
     c.cursor=m.id;saveRow(c,current.secret)
    }
   }
  }finally{flushing=false}
 }
 async function poll(){
  if(closing||polling)return
  polling=true
  try{
   for(const row of rows()){
    const c=JSON.parse(row.body);if(closing||!c.enabled||!bidirectional(c.kind))continue
    const current=()=>{const r=get(c.id);return !!r&&JSON.parse(r.body).enabled&&JSON.parse(r.body).revision===c.revision}
    const prior=runtime(c.id),state=prior?.revision===c.revision?prior:null
    try{
     if(validateChannel(c,row.secret?'present':'').length)continue
     await pollBot(c,unseal(key,row.secret,c.id),state,{fetcher,onMessage:async m=>{
      if(!current()||closing)throw Error('채널 설정 변경')
      if(outbox(c.id).some(o=>o.remoteMessageId===m.messageId))return
      await work.ingestChannel(c,m,()=>current()&&!closing)
     },onCursor:v=>{if(current()&&!closing)saveRuntime(c.id,{...v,revision:c.revision})}})
    }catch(e){if(current()&&!closing){const latest=runtime(c.id);saveRuntime(c.id,{...(latest?.revision===c.revision?latest:{}),revision:c.revision,error:String(e.message||e).slice(0,300)})}}
   }
  }finally{polling=false}
 }
 if(dispatch){pollTimer=setInterval(()=>void poll().catch(console.error),5000);pollTimer.unref();timer=setInterval(()=>void flush().catch(console.error),5000);timer.unref()}
 return {catalog:channelCatalog,list:()=>rows().map(present),save,remove,diagnose,flush,poll,close:async()=>{closing=true;clearInterval(timer);clearInterval(pollTimer);while(flushing||polling)await new Promise(r=>setTimeout(r,50));db.close()}}
}
