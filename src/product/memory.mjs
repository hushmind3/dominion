import {DatabaseSync} from 'node:sqlite'
import {mkdirSync} from 'node:fs'
import {dirname} from 'node:path'
import {randomUUID,createHash} from 'node:crypto'
import {hybridScores,rankMemory,terms,lexical} from './hybrid-retrieval.mjs'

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

// Rust memory_document_chunk: separate evidence records, never owner-confirmed facts.
// Keep private documents in their originating session and rooms in the current
// room transcript; no implicit cross-session or external-channel disclosure.
export function ensureDocumentSchema(db){
 db.exec('CREATE TABLE IF NOT EXISTS product_document_chunk(id TEXT PRIMARY KEY,partition_key TEXT NOT NULL,session_id TEXT NOT NULL,attachment_id TEXT NOT NULL,body TEXT NOT NULL); CREATE INDEX IF NOT EXISTS product_document_scope ON product_document_chunk(partition_key,session_id,attachment_id); CREATE TABLE IF NOT EXISTS product_pdf_extraction(id TEXT PRIMARY KEY,source_sha256 TEXT NOT NULL,body TEXT NOT NULL);')
}
const digest=b=>createHash('sha256').update(b).digest('hex')
export function indexDocument(db,source,text){
 const chars=Array.from(text)
 if(!source.id||!source.sessionId||!source.partitionKey||!source.sha256||!text.trim()||chars.length>200000)fail(400,'문서 색인 원본 오류')
 const write=db.prepare('INSERT OR IGNORE INTO product_document_chunk VALUES(?,?,?,?,?)')
 for(let start=0,index=0;start<chars.length;index++){
  const end=Math.min(start+1600,chars.length),id='document-'+digest(JSON.stringify([source.id,source.sha256,index]))
  const row={id,type:'document',source:'attachment',recordKind:'memory_document_chunk',status:'active',scope:'session',partitionKey:source.partitionKey,sessionId:source.sessionId,sourceAttachmentIds:[source.id],sourceSha256:source.sha256,attachmentName:source.name,chunkIndex:index,startChar:start,endChar:end,text:chars.slice(start,end).join(''),importance:0.55,extractor:'unpdf@2.2.3',createdAt:source.createdAt||now()}
  write.run(id,source.partitionKey,source.sessionId,source.id,JSON.stringify(row))
  if(end===chars.length)break;start=end-120
 }
}
export function storeDocumentExtraction(db,source,result){
 if(typeof result?.text!=='string'||!result.text.trim()||Array.from(result.text).length>200000)fail(422,'PDF 텍스트 추출 실패')
 db.exec('BEGIN IMMEDIATE')
 try{
  db.prepare('INSERT OR IGNORE INTO product_pdf_extraction VALUES(?,?,?)').run(source.id,source.sha256,JSON.stringify(result))
  const cached=db.prepare('SELECT body FROM product_pdf_extraction WHERE id=? AND source_sha256=?').get(source.id,source.sha256)
  if(!cached)fail(409,'문서 추출 원본 불일치')
  indexDocument(db,source,JSON.parse(cached.body).text)
  db.exec('COMMIT')
 }catch(err){db.exec('ROLLBACK');throw err}
}
const tableExists=(db,name)=>!!db.prepare("SELECT 1 FROM sqlite_master WHERE type='table' AND name=?").get(name)
export function searchDocuments(db,query,{partitionKey='local',sessionId,roomSessionId}={},limit=8,{includeUnmatched=false}={}){
 if(typeof query!=='string'||query.length>400||!sessionId)return []
 const q=new Set(tokens(query));if(!q.size)return []
 let sourceSession=sessionId,roomId
 if(partitionKey!=='local'){
  let scope;try{scope=JSON.parse(partitionKey)}catch{return []}
  if(!Array.isArray(scope)||scope[0]!=='room'||!tableExists(db,'product_work'))return []
  roomId=scope[1];const row=db.prepare("SELECT body FROM product_work WHERE kind='room' AND id=?").get(roomId)
  if(!row)return [];const room=JSON.parse(row.body)
  if(room.deleted||!(roomSessionId===room.sessionId&&sessionId===room.sessionId||Object.values(room.nativeSessions||{}).includes(sessionId)))return []
  sourceSession=room.sessionId
 }
 const scores=[],valid=new Map()
 for(const record of db.prepare('SELECT body FROM product_document_chunk WHERE partition_key=? AND session_id=?').iterate(partitionKey,sourceSession)){
  const row=JSON.parse(record.body),score=tokens(row.text).reduce((sum,t)=>sum+Number(q.has(t)),0)
  if(score||includeUnmatched) scores.push({...row,score})
 }
 scores.sort((a,b)=>b.score-a.score||a.id.localeCompare(b.id))
 const out=[]
 for(const row of scores){
  const id=row.sourceAttachmentIds[0]
  if(!valid.has(id)){
   let source
   if(roomId&&tableExists(db,'product_room_attachments')&&tableExists(db,'product_attachment_integrity')){
    source=db.prepare('SELECT a.data,i.sha256,i.size FROM product_room_attachments a JOIN product_attachment_integrity i ON a.id=i.id WHERE a.id=? AND a.session_id=?').get(id,sourceSession)
   }else if(!roomId&&tableExists(db,'product_private_attachment')){
    const r=db.prepare('SELECT meta,data FROM product_private_attachment WHERE id=? AND session_id=?').get(id,sourceSession)
    if(r)source={...JSON.parse(r.meta),data:r.data}
   }
   valid.set(id,source&&source.data.length===source.size&&source.size<=8*1024*1024&&digest(source.data)===source.sha256?source.sha256:null)
  }
  if(valid.get(id)!==row.sourceSha256)continue
  out.push(row);if(out.length>=Math.max(1,Math.min(includeUnmatched?128:8,limit)))break
 }
 return out
}


const kernels={
 'memory.importance':{'recency-uses':{usesWeight:.15,recencyDays:7},fixed:{},'evidence-weighted':{usesWeight:.1,evidenceWeight:.2}},
 'memory.forgetting':{never:{}},
 'memory.compaction':{exact:{},never:{}},
 'memory.compression':{extractive:{maxAgeDays:30,maxImportance:.35,minGroup:2},none:{}}
}
const builtinId=(kind,implementation)=>'algorithm-'+digest(JSON.stringify(['builtin',kind,implementation]))
const builtinAlgorithms=()=>Object.entries(kernels).flatMap(([kind,variants])=>Object.entries(variants).map(([implementation,parameters])=>({id:builtinId(kind,implementation),kind,affects:kind,name:implementation,implementation,variant:implementation,parameters,source:'builtin',status:'available'})))
export function ensureAlgorithms(db){db.exec('CREATE TABLE IF NOT EXISTS product_algorithm(id TEXT PRIMARY KEY,kind TEXT NOT NULL,body TEXT NOT NULL); CREATE TABLE IF NOT EXISTS product_algorithm_active(kind TEXT PRIMARY KEY,id TEXT NOT NULL); CREATE TABLE IF NOT EXISTS product_algorithm_usage(receipt TEXT NOT NULL,algorithm_id TEXT NOT NULL,PRIMARY KEY(receipt,algorithm_id));')}
function algorithmList(db){
 const active=new Map(db.prepare('SELECT * FROM product_algorithm_active').all().map(r=>[r.kind,r.id]))
 return [...builtinAlgorithms(),...db.prepare('SELECT body FROM product_algorithm').all().map(r=>JSON.parse(r.body))].map(r=>({...r,status:r.id===(active.get(r.kind)||builtinId(r.kind,Object.keys(kernels[r.kind])[0]))?'active':'available'}))
}
function activeAlgorithm(db,kind){return algorithmList(db).find(r=>r.kind===kind&&r.status==='active')}
function validateParameters(kind,implementation,input){
 if(!Object.hasOwn(kernels,kind)||!Object.hasOwn(kernels[kind],implementation))fail(400,'실행 가능한 Node 제품 알고리즘만 등록할 수 있습니다.')
 const defaults=kernels[kind][implementation],p=input??{}
 if(!p||typeof p!=='object'||Array.isArray(p)||Object.keys(p).some(k=>!Object.hasOwn(defaults,k)))fail(400,'알고리즘 파라미터 오류')
 const result={...defaults,...p}
 for(const [k,v] of Object.entries(result)){
  if(typeof v!=='number'||!Number.isFinite(v)||v<0)fail(400,'알고리즘 수치 오류')
  if(k==='recencyDays'||k==='maxAgeDays'){if(v<1||v>3650)fail(400,'기간 범위 오류')}
  else if(k==='minGroup'){if(!Number.isInteger(v)||v<2||v>64)fail(400,'그룹 범위 오류')}
  else if(v>1)fail(400,'가중치 범위 오류')
 }
 return result
}

export function openProductMemory(filename){
 mkdirSync(dirname(filename),{recursive:true,mode:0o700})
 const db=new DatabaseSync(filename)
 db.exec('PRAGMA journal_mode=WAL; PRAGMA busy_timeout=5000; PRAGMA foreign_keys=ON;')
 db.exec('CREATE TABLE IF NOT EXISTS product_memory(id TEXT PRIMARY KEY,body TEXT NOT NULL); CREATE TABLE IF NOT EXISTS product_memory_transitions(id TEXT PRIMARY KEY,stable_key TEXT NOT NULL,body TEXT NOT NULL); CREATE INDEX IF NOT EXISTS product_memory_transition_key ON product_memory_transitions(stable_key);')
 db.exec('CREATE TABLE IF NOT EXISTS product_session_scope(session_id TEXT PRIMARY KEY,partition_key TEXT NOT NULL,agent_id TEXT);')
 ensureDocumentSchema(db)
 ensureAlgorithms(db)
 db.exec('CREATE TABLE IF NOT EXISTS product_learning_source(id TEXT PRIMARY KEY,session_id TEXT NOT NULL,sha256 TEXT NOT NULL,body TEXT NOT NULL); CREATE TABLE IF NOT EXISTS product_learning_checkpoint(session_id TEXT NOT NULL,mode TEXT NOT NULL,through_id TEXT NOT NULL,PRIMARY KEY(session_id,mode));')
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
 function sourceMessage(id){
  const r=db.prepare('SELECT * FROM product_learning_source WHERE id=?').get(id)
  if(!r||digest(r.body)!==r.sha256)fail(404,'학습 원문 없음 또는 무결성 오류')
  return {source:JSON.parse(r.body),immutable:true,verified:true}
 }
 const learningDone=(sessionId,mode,through)=>db.prepare('SELECT through_id FROM product_learning_checkpoint WHERE session_id=? AND mode=?').get(sessionId,mode)?.through_id===through
 function bindLearningSession(id){db.prepare('INSERT OR IGNORE INTO product_session_scope VALUES(?,?,?)').run(id,JSON.stringify(['learning',id]),null)}
 function saveLearning(sessionId,mode,through,rows){
  return tx(()=>{
   if(learningDone(sessionId,mode,through))return {memories:0}
   let inserted=0
   for(const r of rows){
    if(r.source.sessionId!==sessionId||r.source.role!=='user'||!r.source.content.includes(r.text))continue
    const text=validateText(r.text),sourceBody=JSON.stringify(r.source),key='memory-learn-'+digest(JSON.stringify([sessionId,r.source.id,text]))
    if(get(key))continue
    db.prepare('INSERT OR IGNORE INTO product_learning_source VALUES(?,?,?,?)').run(r.source.id,sessionId,digest(sourceBody),sourceBody)
    const stored=sourceMessage(r.source.id);if(stored.source.content!==r.source.content||stored.source.sessionId!==sessionId)fail(409,'학습 원문 충돌')
    write({id:key,key,transitionKey:key,text,type:r.type,importance:r.importance,scope:'session',partitionKey:'local',sessionId,status:'active',source:'learn',verification:'source_quote',sourceMessageIds:[r.source.id],evidenceQuote:text,createdAt:now(),uses:0})
    inserted++
   }
   db.prepare('INSERT INTO product_learning_checkpoint VALUES(?,?,?) ON CONFLICT(session_id,mode) DO UPDATE SET through_id=excluded.through_id').run(sessionId,mode,through)
   return {memories:inserted}
  })
 }
 function restoreArchived(id){
  return tx(()=>{
   const r=get(id);if(!r||r.status!=='archived'||!r.compressedInto&&!r.compactedInto)fail(409,'압축 보관된 기억만 복원할 수 있습니다.')
   const parent=get(r.compressedInto||r.compactedInto)
   if(r.compressedInto&&parent?.source==='compression'&&parent.compressedFrom?.includes(id)){
    for(const child of parent.compressedFrom){const old=get(child);if(old?.status==='archived'&&old.compressedInto===parent.id)write({...old,status:'active',compressedInto:null,archiveReason:null,restoredAt:now()})}
    write({...parent,status:'archived',archiveReason:'owner restored original evidence'})
   }else if(r.compactedInto)write({...r,status:'active',compactedInto:null,archiveReason:null,restoredAt:now()})
   else fail(409,'압축 원본 관계 확인 실패')
   return present(get(id))
  })
 }
 function recallFacts(query,scope){
  const rows=all(),active=rows.filter(r=>visible(r,scope)&&typeof r.text==='string'),byId=new Map(active.map(r=>[r.id,r])),q=terms(query)
  const match=r=>lexical(q,terms(r.text)),fields=['scope','partitionKey','sessionId','agentId','sourceAuthorKey','type']
  for(const r of rows){
   if(r.status!=='archived'||!r.compressedInto||r.archiveReason!=='extractive compression; original evidence preserved')continue
   const summary=byId.get(r.compressedInto)
   if(summary?.source!=='compression'||!summary.compressedFrom?.includes(r.id)||!fields.every(k=>r[k]===summary[k])||!visible({...r,status:'active'},scope)||match(r)<=match(summary))continue
   active.push({...r,retrievalSource:'compressed_archive'})
  }
  return active
 }
 async function searchHybrid(query,scope={},limit=8,options={}){
  if(typeof query!=='string'||query.length>400)fail(400,'검색어는 400자 이하여야 합니다.')
  const facts=recallFacts(query,scope).sort((a,b)=>String(b.createdAt||'').localeCompare(String(a.createdAt||''))).slice(0,128)
  const docs=searchDocuments(db,query,scope,128,{includeUnmatched:true})
  const rows=[...facts,...docs].slice(0,128),{scores,method}=await hybridScores(query,rows.map(r=>r.text),options)
  if(options.signal?.aborted)return []
  const liveDocs=new Set(searchDocuments(db,query,scope,128,{includeUnmatched:true}).map(r=>r.id))
  const algorithm=activeAlgorithm(db,'memory.importance')
  return rankMemory(rows,query,scores,method,Date.now(),algorithm).map(r=>({...r,algorithmId:algorithm.id})).filter(r=>r.recordKind==='memory_document_chunk'?liveDocs.has(r.id):(()=>{const current=get(r.id);return current&&current.text===r.text&&(visible(current,scope)||r.retrievalSource==='compressed_archive'&&recallFacts(query,scope).some(x=>x.id===r.id))})()).slice(0,Math.max(1,Math.min(12,limit)))
 }
 function recordContextUse(ids,scope,receipt,algorithmId){
  if(typeof receipt!=='string'||!receipt||receipt.length>256)fail(400,'기억 전달 영수증 오류')
  return tx(()=>{
   db.exec('CREATE TABLE IF NOT EXISTS product_memory_recall(receipt TEXT NOT NULL,memory_id TEXT NOT NULL,PRIMARY KEY(receipt,memory_id))')
   let recorded=0
   for(const id of new Set(ids)){const r=get(id);if(!r||!visible(r,scope))continue
    if(db.prepare('INSERT OR IGNORE INTO product_memory_recall VALUES(?,?)').run(receipt,id).changes){write({...r,uses:Math.min(Number.MAX_SAFE_INTEGER,(Number(r.uses)||0)+1),lastUsedAt:now()});recorded++}
   }
   if(recorded&&typeof algorithmId==='string'&&algorithmList(db).some(a=>a.id===algorithmId&&a.kind==='memory.importance'))db.prepare('INSERT OR IGNORE INTO product_algorithm_usage VALUES(?,?)').run(receipt,algorithmId)
   return recorded
  })
 }
 function maintenance({apply=false,at=Date.now()}={}){
  // Original forget kernel is "never": candidates only, no deletion.
  return tx(()=>{
   const compression=activeAlgorithm(db,'memory.compression'),compact=activeAlgorithm(db,'memory.compaction'),p=compression.parameters
   const old=(r,days=30)=>at-Date.parse(r.lastUsedAt||r.learnedAt||r.createdAt)>=days*86400000
   const rows=all().filter(r=>r.status==='active'&&!r.key&&!r.transitionKey&&['fact','lesson'].includes(r.type)&&typeof r.text==='string'&&r.source!=='compression')
   const forget=rows.filter(r=>old(r)&&Number(r.importance??.5)<.3).map(r=>r.id).sort()
   const identity=r=>JSON.stringify([r.partitionKey,r.scope,r.agentId,r.sessionId,r.sourceAuthorKey,r.type])
   const canonical=r=>r.text.trim().replace(/\s+/g,' ').toLowerCase()
   rows.sort((a,b)=>Number(b.importance??.5)-Number(a.importance??.5)||(b.sourceMessageIds?.length||0)-(a.sourceMessageIds?.length||0)||String(b.createdAt||'').localeCompare(String(a.createdAt||''))||a.id.localeCompare(b.id))
   const kept=new Map(),duplicates=[],active=[]
   for(const r of rows){const k=identity(r)+':'+canonical(r);if(compact.implementation==='exact'&&kept.has(k))duplicates.push({id:r.id,keeper:kept.get(k)});else{kept.set(k,r.id);active.push(r)}}
   const groups=new Map(),clusters=[]
   for(const r of active.filter(r=>compression.implementation==='extractive'&&old(r,p.maxAgeDays)&&Number(r.importance??.5)<=p.maxImportance)){const k=identity(r);if(!groups.has(k))groups.set(k,[]);groups.get(k).push(r)}
   for(const group of groups.values()){
    for(let start=0;start<group.length;start+=64){
     const local=[]
     for(const r of group.slice(start,start+64)){const t=terms(r.text),match=local.find(g=>g.reduce((n,v)=>n+lexical(t,terms(v.text)),0)/g.length>=.65);if(match)match.push(r);else local.push([r])}
     for(const g of local)if(g.length>=p.minGroup){const ids=g.map(r=>r.id).sort(),budget=Math.max(60,Math.floor(g.reduce((n,r)=>n+Array.from(r.text).length,0)*.7/g.length));const text='압축된 기억: '+g.map(r=>Array.from(r.text).slice(0,budget).join('')).join(' | ');if(text.length<g.reduce((n,r)=>n+r.text.length,0))clusters.push({ids,text,group:g})}
    }
   }
   if(apply){
    for(const d of duplicates){const r=get(d.id);write({...r,status:'archived',compactedInto:d.keeper,archiveReason:'exact duplicate within a memory scope',archivedAt:now()})}
    for(const x of clusters){const first=x.group[0],id='memory-compressed-'+digest(JSON.stringify(x.ids));if(get(id))continue
     const summary={id,text:x.text,type:first.type,scope:first.scope,partitionKey:first.partitionKey,sessionId:first.sessionId,agentId:first.agentId,sourceAuthorKey:first.sourceAuthorKey,status:'active',source:'compression',lossySummary:true,compressedFrom:x.ids,sourceMessageIds:[...new Set(x.group.flatMap(r=>r.sourceMessageIds||[]))],importance:Math.max(...x.group.map(r=>Number(r.importance??.5))),createdAt:now(),uses:0}
     write(summary);for(const original of x.group)write({...original,status:'archived',compressedInto:id,archiveReason:'extractive compression; original evidence preserved',archivedAt:now()})
    }
   }
   return {forgetCandidates:forget,duplicates,compression:clusters.map(x=>({ids:x.ids,text:x.text})),applied:apply,deleted:0}
  })
 }

 function registerAlgorithm(body){
  const kind=body.kind,implementation=body.implementation??body.variant,name=body.name,description=body.description??''
  if(typeof name!=='string'||!name.trim()||name.length>128||typeof description!=='string'||description.length>4096)fail(400,'알고리즘 이름 또는 설명 오류')
  const parameters=validateParameters(kind,implementation,body.parameters),id='algorithm-'+randomUUID(),row={id,kind,affects:kind,name,implementation,variant:implementation,description,parameters,source:'owner',status:'available',createdAt:now()}
  db.prepare('INSERT INTO product_algorithm VALUES(?,?,?)').run(id,kind,JSON.stringify(row));return row
 }
 function activateAlgorithm(id,force){
  return tx(()=>{const r=algorithmList(db).find(a=>a.id===id);if(!r)fail(404,'알고리즘 없음')
   if(r.status==='active')return r
   if(force!==true)fail(409,'검증된 평가 근거가 없는 후보는 명시적 force가 필요합니다.')
   db.prepare('INSERT INTO product_algorithm_active VALUES(?,?) ON CONFLICT(kind) DO UPDATE SET id=excluded.id').run(r.kind,r.id)
   return {...r,status:'active'}
  })
 }
 function algorithmStats(){
  const counts=new Map(db.prepare('SELECT algorithm_id,COUNT(*) AS uses FROM product_algorithm_usage GROUP BY algorithm_id').all().map(r=>[r.algorithm_id,Number(r.uses)]))
  return algorithmList(db).map(a=>({id:a.id,kind:a.kind,variant:a.implementation,implementation:a.implementation,status:a.status,uses:counts.get(a.id)||0,successes:null,successRate:null}))
 }

 return {algorithms:()=>algorithmList(db),registerAlgorithm,activateAlgorithm,algorithmStats,sourceMessage,learningDone,bindLearningSession,saveLearning,restoreArchived,searchHybrid,recordContextUse,maintenance,add,revise,remove,list,search,searchDocuments:(query,scope,limit)=>searchDocuments(db,query,scope,limit),transitions,sessionScope,close:()=>db.close()}
}
