// Explicit, read-only Rust database import. No live jobs, credentials,
// native Pi JSONL files, or extensions are imported or modified.
import {DatabaseSync} from 'node:sqlite'
import {createHash} from 'node:crypto'
import {existsSync,realpathSync,statSync,mkdirSync} from 'node:fs'
import {resolve,dirname} from 'node:path'

const hash=(...v)=>createHash('sha256').update(JSON.stringify(v)).digest('hex').slice(0,40)
const object=value=>{const v=typeof value==='string'?JSON.parse(value):value;if(!v||Array.isArray(v)||typeof v!=='object')throw Error('레거시 JSON 객체가 아닙니다.');return v}
const date=(x,fallback='1970-01-01T00:00:00.000Z')=>{const t=Date.parse(x);return Number.isFinite(t)?new Date(t).toISOString():fallback}
const count=(v,fallback,min,max)=>Number.isSafeInteger(v)&&v>=min&&v<=max?v:fallback
const tables=['records','messages','memory_transitions']
export function migrateRust({source,destination,mapping,apply=false,catalog}){
 const map=object(mapping),namespace=map.sourceId
 if(typeof namespace!=='string'||!/^[A-Za-z0-9_.-]{1,100}$/.test(namespace))throw Error('고정된 sourceId(영문·숫자·_.-)가 필요합니다.')
 if(!existsSync(source)||!statSync(source).isFile())throw Error('원본 SQLite 파일이 없습니다.')
 const srcPath=realpathSync(source),dstPath=existsSync(destination)?realpathSync(destination):resolve(destination)
 if(srcPath===dstPath)throw Error('원본과 대상 DB가 같을 수 없습니다.')
 if(existsSync(dstPath)){const a=statSync(srcPath),b=statSync(dstPath);if(a.dev===b.dev&&a.ino===b.ino)throw Error('원본과 대상 파일이 동일합니다.')}
 const ids=object(map.agents||{}),roomIds=new Map(),sessionIds=new Map(),messageIds=new Map(),memoryIds=new Map(),keyIds=new Map()
 const stable=(kind,id)=>'legacy-'+kind+'-'+hash(namespace,kind,id)
 const agent=id=>typeof id==='string'&&Object.hasOwn(ids,id)&&typeof ids[id]==='string'?ids[id]:undefined
 const sourceDb=new DatabaseSync(srcPath,{readOnly:true})
 let target
 try{
  sourceDb.exec('PRAGMA query_only=ON; BEGIN;')
  const available=new Set(sourceDb.prepare("SELECT name FROM sqlite_schema WHERE type='table'").all().map(r=>r.name))
  if(!available.has('records')||!available.has('messages'))throw Error('원본 Rust records/messages 스키마가 없습니다.')
  const records=kind=>sourceDb.prepare('SELECT id,data,created_at,updated_at FROM records WHERE kind=? ORDER BY created_at,rowid').all(kind).map(r=>({...object(r.data),id:r.id,createdAt:date(object(r.data).createdAt,r.created_at),updatedAt:date(object(r.data).updatedAt,r.updated_at)}))
  const rooms=records('room'),memories=records('memory'),knowledge=records('room_knowledge')
  const report={sourceId:namespace,apply,rooms:0,messages:0,knowledge:0,activeMemories:0,archivedMemories:0,transitions:0,skippedRooms:[],archivedRecords:0,inserted:0,existing:0}
  const work=[],memory=[],transitions=[],archives=[]
  const archive=(kind,id,body)=>{archives.push({kind,id:String(id),body});report.archivedRecords++}
  for(const room of rooms){
   archive('room',room.id,room)
   const members=Array.isArray(room.agentIds)?room.agentIds.map(agent):[]
   const valid=members.length&&members.every(Boolean)&&new Set(members).size===members.length
   if(map.importRooms!==true||!valid||!room.sessionId||typeof map.cwd!=='string'||!map.cwd.trim()||catalog&&members.some(id=>!catalog.agents.some(a=>a.id===id&&a.enabled!==false))){
    report.skippedRooms.push({id:room.id,name:room.name,reason:map.importRooms!==true?'방 가져오기 미선택':'참가자·세션·작업 폴더 매핑 필요'});continue
   }
   if(sessionIds.has(room.sessionId)){report.skippedRooms.push({id:room.id,name:room.name,reason:'중복 원본 세션'});continue}
   const id=stable('room',room.id),sessionId=stable('session',room.sessionId)
   roomIds.set(room.id,id);sessionIds.set(room.sessionId,sessionId)
   work.push({kind:'room',row:{id,sessionId,name:String(room.name||'이전 대화방').slice(0,160),topic:String(room.topic||'').slice(0,16000),description:String(room.description||'').slice(0,4000),ownerName:String(room.ownerName||'나').slice(0,100),cwd:map.cwd,agentIds:members,routingMode:['discussion','round_robin','mentioned'].includes(room.routingMode)?room.routingMode:'discussion',executionMode:'sequential',rounds:count(room.rounds,3,1,100000),maxTurns:count(room.maxTurns,0,0,100000),tokenBudget:count(room.tokenBudget,0,0,10000000),contextBudgetTokens:count(room.contextBudgetTokens,2000,1,1000000),toolsEnabled:false,autoLearning:false,autoModels:true,models:[],nativeSessions:{},nextSpeakerIndex:0,createdAt:room.createdAt,updatedAt:room.updatedAt,legacySourceId:room.id}})
   report.rooms++
  }
  // Copy original user/assistant history only into mapped product rooms.
  // All other message rows are retained in an inert archive, not Pi sessions.
  for(const m of sourceDb.prepare('SELECT id,session_id,role,content,reasoning,agent_id,tool_calls,tool_call_id,metadata,created_at FROM messages ORDER BY created_at,rowid').iterate()){
   const metadata=object(m.metadata||'{}')
   archive('message',m.id,{...m,metadata})
   const sessionId=sessionIds.get(m.session_id)
   if(!sessionId||!['user','assistant'].includes(m.role)||typeof m.content!=='string'||m.role==='assistant'&&!agent(m.agent_id))continue
   const id=stable('message',m.id);messageIds.set(m.id,id)
   work.push({kind:'message',row:{id,session_id:sessionId,role:m.role,agent_id:m.role==='assistant'?agent(m.agent_id):null,content:m.content,reasoning:m.reasoning||'',created_at:date(m.created_at),metadata:{legacyImported:true,legacySourceId:m.id,authorKind:m.role==='user'?'legacy':'agent',legacyAuthor:metadata.origin?.authorName||metadata.ownerName||undefined}}})
   report.messages++
  }
  for(const k of knowledge){
   archive('room_knowledge',k.id,k)
   const roomId=roomIds.get(k.roomId)
   if(!roomId||typeof k.text!=='string'||!k.text.trim())continue
   const sessionId=sessionIds.get(k.sessionId)||work.find(x=>x.kind==='room'&&x.row.id===roomId)?.row.sessionId
   const sources=(Array.isArray(k.sources)?k.sources:[]).filter(s=>messageIds.has(s.messageId)).map(s=>({messageId:messageIds.get(s.messageId),role:s.role,agentId:agent(s.agentId),agentName:s.agentName,model:s.model,quote:s.quote,legacySourceMessageId:s.messageId}))
   if(!sources.length)continue
   // Historic knowledge is shown, but only exact matching source evidence
   // may remain active. No model-produced claim is upgraded.
   const grounded=sources.every(s=>typeof s.quote==='string'&&s.quote.trim().length>=4&&work.find(x=>x.kind==='message'&&x.row.id===s.messageId)?.row.content.includes(s.quote))
   const row={id:stable('knowledge',k.id),roomId,sessionId,type:['claim','hypothesis','conclusion','correction'].includes(k.type)?k.type:'claim',text:k.text,topic:String(k.topic||''),status:grounded&&k.status==='active'?'active':'archived',verification:'legacy_unverified',confidence:0.3,sources,createdAt:k.createdAt,updatedAt:k.updatedAt,legacySourceId:k.id}
   work.push({kind:'knowledge',row});report.knowledge++
  }
  for(const m of memories){
   archive('memory',m.id,m)
   if(typeof m.text!=='string'||!m.text.trim()||Array.from(m.text).length>2000)continue
   const id=stable('memory',m.id),oldKey=m.transitionKey||m.key||m.id
   const key=stable('memory-key',JSON.stringify([m.partitionKey||'local',m.agentId||'',oldKey]))
   memoryIds.set(m.id,id);keyIds.set(m.id,key)
  }
  for(const m of memories){
   if(!memoryIds.has(m.id))continue
   const id=memoryIds.get(m.id),key=keyIds.get(m.id),oldScope=m.scope||'shared',owner=agent(m.agentId||(!['global','shared','session','agent'].includes(oldScope)?oldScope:undefined))
   const scope=['global','shared','session','agent'].includes(oldScope)?oldScope:'agent'
   let partition=m.partitionKey||'local'
   if(partition!=='local'){try{const [type,old]=JSON.parse(partition);partition=type==='room'&&roomIds.has(old)?JSON.stringify(['room',roomIds.get(old)]):'legacy-isolated:'+namespace}catch{partition='legacy-isolated:'+namespace}}
   const ownerManual=!['learn','agent'].includes(m.source)&&['user','owner','manual',undefined,null].includes(m.source)
   const safeActive=ownerManual&&scope!=='session'&&(scope!=='agent'||!!owner)&&!partition.startsWith('legacy-isolated:')&&(scope!=='global'||map.activateGlobalMemories===true)&&m.enabled!==false&&(!m.status||m.status==='active')&&(!m.expiresAt||Date.parse(m.expiresAt)>Date.now())
   const row={...m,id,key,transitionKey:key,scope,partitionKey:partition,agentId:owner,sessionId:undefined,source:'legacy_import',legacySource:m.source,legacySourceId:m.id,legacyScope:oldScope,legacyPartitionKey:m.partitionKey,legacySessionId:m.sessionId,legacySourceMessageIds:Array.isArray(m.sourceMessageIds)?m.sourceMessageIds:[],sourceMessageIds:(Array.isArray(m.sourceMessageIds)?m.sourceMessageIds:[]).map(x=>messageIds.get(x)).filter(Boolean),supersededBy:memoryIds.get(m.supersededBy),status:safeActive?'active':m.status==='superseded'?'superseded':'archived',verification:safeActive?'legacy_owner_record':'legacy_unverified',createdAt:m.createdAt,updatedAt:m.updatedAt}
   memory.push(row);if(safeActive)report.activeMemories++;else report.archivedMemories++
  }
  if(available.has('memory_transitions')){
   for(const t of sourceDb.prepare('SELECT * FROM memory_transitions ORDER BY occurred_at,rowid').iterate()){
    archive('memory_transition',t.id,t)
    const from=memoryIds.get(t.from_memory_id),to=memoryIds.get(t.to_memory_id),key=keyIds.get(t.from_memory_id)
    if(!from||!to||!key||key!==keyIds.get(t.to_memory_id))continue
    const row={id:stable('transition',t.id),partitionKey:memory.find(m=>m.id===to)?.partitionKey||'local',agentId:agent(t.agent_id)||'default',key,fromMemoryId:from,toMemoryId:to,occurredAt:date(t.occurred_at),kind:t.transition_kind,sourceMessageIds:[],evidenceQuote:t.evidence_quote||null,before:{...object(t.before_snapshot),id:from},after:{...object(t.after_snapshot),id:to},legacySourceId:t.id}
    transitions.push(row);report.transitions++
   }
  }
  for(const kind of ['agent','session','experience','improvement','agent_growth','room_agent_cursor','room_learning_checkpoint'])for(const row of records(kind))archive(kind,row.id,row)
  if(available.has('message_archive'))for(const row of sourceDb.prepare('SELECT * FROM message_archive ORDER BY rowid').iterate())archive('message_archive',row.id,row)
  if(!apply)return report
  if(map.importRooms===true&&!catalog)throw Error('방 이식은 실제 Pi 참가자 목록 확인이 필요합니다.')
  mkdirSync(dirname(dstPath),{recursive:true,mode:0o700})
  target=new DatabaseSync(dstPath)
  target.exec("PRAGMA busy_timeout=5000; PRAGMA journal_mode=WAL; CREATE TABLE IF NOT EXISTS product_work(kind TEXT NOT NULL,id TEXT NOT NULL,body TEXT NOT NULL,PRIMARY KEY(kind,id)); CREATE TABLE IF NOT EXISTS product_memory(id TEXT PRIMARY KEY,body TEXT NOT NULL); CREATE TABLE IF NOT EXISTS product_memory_transitions(id TEXT PRIMARY KEY,stable_key TEXT NOT NULL,body TEXT NOT NULL); CREATE INDEX IF NOT EXISTS product_memory_transition_key ON product_memory_transitions(stable_key); CREATE TABLE IF NOT EXISTS product_legacy_archive(source_id TEXT NOT NULL,kind TEXT NOT NULL,legacy_id TEXT NOT NULL,body TEXT NOT NULL,PRIMARY KEY(source_id,kind,legacy_id)); CREATE TABLE IF NOT EXISTS product_legacy_import(source_id TEXT PRIMARY KEY,mapping_hash TEXT NOT NULL); BEGIN IMMEDIATE;")
  try{
   const mappingHash=hash(map),prior=target.prepare('SELECT mapping_hash FROM product_legacy_import WHERE source_id=?').get(namespace)
   if(prior&&prior.mapping_hash!==mappingHash)throw Error('같은 sourceId의 매핑이 달라졌습니다. 기존 데이터는 변경하지 않습니다.')
   const insert=(sql,...values)=>{const result=target.prepare(sql).run(...values);if(result.changes)report.inserted++;else report.existing++}
   for(const row of archives)insert('INSERT OR IGNORE INTO product_legacy_archive VALUES(?,?,?,?)',namespace,row.kind,row.id,JSON.stringify(row.body))
   for(const {kind,row} of work)insert('INSERT OR IGNORE INTO product_work VALUES(?,?,?)',kind,row.id,JSON.stringify(row))
   for(const row of memory)insert('INSERT OR IGNORE INTO product_memory VALUES(?,?)',row.id,JSON.stringify(row))
   for(const row of transitions)insert('INSERT OR IGNORE INTO product_memory_transitions VALUES(?,?,?)',row.id,row.key,JSON.stringify(row))
   target.prepare('INSERT OR IGNORE INTO product_legacy_import VALUES(?,?)').run(namespace,mappingHash)
   target.exec('COMMIT');return report
  }catch(e){target.exec('ROLLBACK');throw e}
 }finally{try{sourceDb.exec('ROLLBACK')}catch{}sourceDb.close();target?.close()}
}
