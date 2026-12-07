import {test} from 'node:test'
import assert from 'node:assert/strict'
import {DatabaseSync} from 'node:sqlite'
import {mkdtemp,rm,readFile} from 'node:fs/promises'
import {tmpdir} from 'node:os'
import {join} from 'node:path'
import {migrateRust} from '../src/product/migrate-rust.mjs'
import {openProductMemory} from '../src/product/memory.mjs'
import {openProductWork} from '../src/product/work.mjs'

test('Rust migration is explicit, read-only, idempotent, and does not replay jobs or widen memory scope',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-rust-import-')),source=join(dir,'dominion.sqlite'),destination=join(dir,'product.sqlite')
 const db=new DatabaseSync(source)
 db.exec("CREATE TABLE records(kind TEXT,id TEXT,data TEXT,created_at TEXT,updated_at TEXT,PRIMARY KEY(kind,id));CREATE TABLE messages(id TEXT PRIMARY KEY,session_id TEXT,role TEXT,content TEXT,reasoning TEXT,agent_id TEXT,tool_calls TEXT,tool_call_id TEXT,metadata TEXT,created_at TEXT);CREATE TABLE secrets(name TEXT PRIMARY KEY,value TEXT);")
 const stamp='2026-01-01T00:00:00Z',put=(kind,id,value)=>db.prepare('INSERT INTO records VALUES(?,?,?,?,?)').run(kind,id,JSON.stringify(value),stamp,stamp)
 put('room','r',{name:'legacy room',sessionId:'s',agentIds:['old-a'],toolsEnabled:true,autoLearning:true})
 put('memory','m1',{text:'manual fact',scope:'shared',source:'user',status:'active'})
 put('memory','m2',{text:'private old session',scope:'session',sessionId:'s',source:'learn',status:'active'})
 put('memory','m3',{text:'global legacy',scope:'global',source:'user',status:'active'})
 put('job','j',{kind:'prompt',status:'queued',input:{prompt:'must not execute'}})
 db.prepare('INSERT INTO messages VALUES(?,?,?,?,?,?,?,?,?,?)').run('u','s','user','old text','',null,null,null,'{}',stamp)
 db.prepare('INSERT INTO messages VALUES(?,?,?,?,?,?,?,?,?,?)').run('a','s','assistant','old response','','old-a',null,null,'{}',stamp)
 db.prepare('INSERT INTO secrets VALUES(?,?)').run('api','secret-never-copy')
 db.close()
 const before=await readFile(source),mapping={sourceId:'fixture',importRooms:true,cwd:'/fixture',agents:{'old-a':'global:new-a'}},catalog={agents:[{id:'global:new-a',enabled:true}]}
 try{
  const preview=migrateRust({source,destination,mapping})
  assert.equal(preview.rooms,1);assert.equal(preview.activeMemories,1);assert.equal(preview.archivedMemories,2)
  const applied=migrateRust({source,destination,mapping,catalog,apply:true});assert.equal(applied.messages,2);assert.ok(applied.inserted>0)
  const again=migrateRust({source,destination,mapping,catalog,apply:true});assert.equal(again.inserted,0)
  assert.deepEqual(await readFile(source),before)
  const work=openProductWork(destination,{}, {dispatch:false}),memory=openProductMemory(destination)
  try{
   const room=work.listRooms()[0];assert.equal(room.toolsEnabled,false);assert.equal(room.autoLearning,false);assert.deepEqual(room.agentIds,['global:new-a']);assert.equal(work.messages(room.id).length,2);assert.equal(work.jobs().length,0)
   assert.equal(memory.search('manual',{}).length,1);assert.equal(memory.search('private',{}).length,0);assert.equal(memory.search('global',{}).length,0)
  }finally{await work.close();memory.close()}
  assert.throws(()=>migrateRust({source,destination,mapping:{...mapping,activateGlobalMemories:true},catalog,apply:true}),/매핑이 달라졌습니다/)
  assert.ok(!(await readFile(destination)).includes(Buffer.from('secret-never-copy')))
 }finally{await rm(dir,{recursive:true,force:true})}
})
