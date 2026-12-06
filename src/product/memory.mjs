import {DatabaseSync} from 'node:sqlite'
import {mkdirSync} from 'node:fs'
import {dirname} from 'node:path'
import {randomUUID} from 'node:crypto'

// Port of branch2 2a3ce003:
// src/api/services/conversation/memory.rs (revise_memory, memory_transitions)
// src/engine/services/conversation/memory.rs (retrieval_eligible, visible).
// Product facts only: no independent agent, transcript or model runtime.
const fail=(status,message)=>{throw Object.assign(Error(message),{status})}
const now=()=>new Date().toISOString()
const id=()=> 'memory-'+randomUUID()
const tokens=text=>{const out=new Set();for(const match of String(text).normalize('NFKC').toLowerCase().matchAll(/[\p{L}\p{N}]+/gu)){const t=match[0];out.add(t);if(/[^\x00-\x7f]/.test(t))for(let i=0;i<t.length-1&&out.size<1200;i++)out.add(t.slice(i,i+2));if(out.size>=1200)break}return [...out]}
export function retrievalEligible(record,at=Date.now()){
 if(['superseded','deleted','draft','archived'].includes(record.status)||record.enabled===false)return false
 if(record.expiresAt!=null&&!(Date.parse(record.expiresAt)>at))return false
 return true
}
export function visible(record,{partitionKey='local',sessionId,agentId}={},at=Date.now()){
 if(!retrievalEligible(record,at))return false
 if(record.scope==='global')return true
 const scope=record.scope||'shared'
 if(record.partitionKey!=null){
  if(record.partitionKey!==partitionKey)return false
  if(scope==='session')return !!sessionId&&record.sessionId===sessionId
  if(scope==='shared')return true
  return !!agentId&&(record.agentId||'default')===agentId
 }
 if(['learn','agent'].includes(record.source))return partitionKey==='local'&&!!sessionId&&record.sessionId===sessionId&&record.agentId===agentId
 if(partitionKey!=='local'){
  let room=false;try{room=JSON.parse(partitionKey)[0]==='room'}catch{}
  if(room?record.shareWithRooms!==true:record.shareWithChannels!==true)return false
 }
 if(scope==='shared')return true
 if(scope==='session')return !!sessionId&&record.sessionId===sessionId
 return !!agentId&&(scope==='agent'?record.agentId:scope)===agentId
}
function validateText(text){if(typeof text!=='string'||!text.trim()||Array.from(text.trim()).length>2000)fail(400,'기억은 1~2000자여야 합니다.');return text.trim()}
export function openProductMemory(filename){
 mkdirSync(dirname(filename),{recursive:true,mode:0o700})
 const db=new DatabaseSync(filename)
 db.exec('PRAGMA journal_mode=WAL; PRAGMA busy_timeout=5000; PRAGMA foreign_keys=ON;')
 db.exec('CREATE TABLE IF NOT EXISTS product_memory(id TEXT PRIMARY KEY,body TEXT NOT NULL); CREATE TABLE IF NOT EXISTS product_memory_transitions(id TEXT PRIMARY KEY,stable_key TEXT NOT NULL,body TEXT NOT NULL); CREATE INDEX IF NOT EXISTS product_memory_transition_key ON product_memory_transitions(stable_key);')
 db.exec('CREATE TABLE IF NOT EXISTS product_session_scope(session_id TEXT PRIMARY KEY,partition_key TEXT NOT NULL,agent_id TEXT);')
 const sessionScope=sessionId=>{const row=db.prepare('SELECT * FROM product_session_scope WHERE session_id=?').get(sessionId);return {sessionId,partitionKey:row?.partition_key||'local',...(row?.agent_id?{agentId:row.agent_id}:{})}}
 const getStmt=db.prepare('SELECT body FROM product_memory WHERE id=?'),put=db.prepare('INSERT INTO product_memory(id,body) VALUES(?,?) ON CONFLICT(id) DO UPDATE SET body=excluded.body'),scan=db.prepare('SELECT body FROM product_memory')
 const get=id=>{const row=getStmt.get(id);return row?JSON.parse(row.body):null}
 const all=()=>scan.all().map(r=>JSON.parse(r.body))
 const write=row=>put.run(row.id,JSON.stringify(row))
 const tx=fn=>{db.exec('BEGIN IMMEDIATE');try{const v=fn();db.exec('COMMIT');return v}catch(e){db.exec('ROLLBACK');throw e}}
 const present=r=>({...r,retrievalEligible:retrievalEligible(r)})
 function add(input){
  const text=validateText(input.text),scope=input.scope||'shared',agentId=input.agentId,sessionId=input.sessionId
  if(!['shared','global','session','agent'].includes(scope))fail(400,'지원하지 않는 기억 범위')
  if(scope==='agent'&&(typeof agentId!=='string'||!agentId.trim()))fail(400,'에이전트 선택 필요')
  if(scope==='session'&&(typeof sessionId!=='string'||!sessionId.trim()))fail(400,'세션 선택 필요')
  const stamp=now(),key=id(),row={id:key,key,transitionKey:key,text,scope,partitionKey:'local',...(scope==='agent'?{agentId}:{}),...(scope==='session'?{sessionId}:{}),status:'active',source:'user',verification:'owner_confirmed',sourceMessageIds:[],evidenceQuote:null,createdAt:stamp,validFrom:stamp,uses:0}
  return tx(()=>{write(row);return present(row)})
 }
 function revise(oldId,input){
  const text=validateText(input.text)
  return tx(()=>{
   const old=get(oldId);if(!old)fail(404,'기억을 찾을 수 없습니다.')
   if(!retrievalEligible(old))fail(409,'이전·보관된 기억을 다시 활성화하지 않습니다.')
   if(old.text.trim()===text)return present(old)
   const stamp=now(),newId=id(),key=old.key||old.transitionKey||old.id
   const superseded={...old,status:'superseded',supersededBy:newId,supersededAt:stamp,validUntil:stamp,transitionKey:key}
   const current={...old,id:newId,text,status:'active',source:'user',verification:'owner_corrected',sourceMessageIds:[],evidenceQuote:null,sourceAttachmentIds:[],sourceSha256:null,changeSourceMessageIds:[],changeEvidenceQuote:null,changeKind:'owner_edit',transitionKey:key,supersededBy:null,supersededAt:null,validUntil:null,archiveReason:null,lastUsedAt:null,uses:0,createdAt:stamp,validFrom:stamp}
   const event={id:'memory-transition-'+randomUUID(),partitionKey:old.partitionKey||'local',agentId:old.agentId||'default',key,fromMemoryId:oldId,toMemoryId:newId,occurredAt:stamp,kind:'owner_edit',sourceMessageIds:[],evidenceQuote:'',before:old,after:current}
   write(superseded);write(current);db.prepare('INSERT INTO product_memory_transitions VALUES(?,?,?)').run(event.id,key,JSON.stringify(event))
   return present(current)
  })
 }
 function remove(oldId){return tx(()=>{const row=get(oldId);if(!row)fail(404,'기억을 찾을 수 없습니다.');const key=row.transitionKey||row.key||row.id; // Explicit owner deletion purges the entire fact family, including retained copies.
  for(const item of all())if((item.transitionKey||item.key||item.id)===key)db.prepare('DELETE FROM product_memory WHERE id=?').run(item.id)
  db.prepare('DELETE FROM product_memory_transitions WHERE stable_key=?').run(key);return {deleted:true,id:oldId}
 })}
 function transitions(id){const row=get(id);if(!row)fail(404,'기억을 찾을 수 없습니다.');return {memoryId:id,events:db.prepare('SELECT body FROM product_memory_transitions WHERE stable_key=? ORDER BY rowid').all(row.transitionKey||row.key||id).map(r=>JSON.parse(r.body))}}
 function list(){return all().sort((a,b)=>b.createdAt.localeCompare(a.createdAt)||a.id.localeCompare(b.id)).map(present)}
 function search(query,scope={},limit=8){
  if(typeof query!=='string'||query.length>400)fail(400,'검색어는 400자 이하여야 합니다.')
  const q=new Set(tokens(query));const n=Math.max(1,Math.min(40,Number(limit)||8))
  return all().filter(r=>visible(r,scope)).map(r=>({...r,score:tokens(r.text).reduce((sum,t)=>sum+(q.has(t)?1:0),0)})).filter(r=>!q.size||r.score>0).sort((a,b)=>b.score-a.score||b.createdAt.localeCompare(a.createdAt)||a.id.localeCompare(b.id)).slice(0,n).map(present)
 }
 return {add,revise,remove,list,search,transitions,sessionScope,close:()=>db.close()}
}
