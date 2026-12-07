import {test} from 'node:test';
import assert from 'node:assert/strict';
import {DatabaseSync} from 'node:sqlite';
import {mkdtemp,rm,mkdir,readFile,writeFile,lstat} from 'node:fs/promises';
import {join} from 'node:path';
import {tmpdir} from 'node:os';
import {productBackups} from '../src/product/backup.mjs';

async function fixture(){
 const dir=await mkdtemp(join(tmpdir(),'dominion-backup-integration-'));
 const dbPath=join(dir,'dominion-product.sqlite');
 const db=new DatabaseSync(dbPath);
 db.exec('CREATE TABLE sample(value TEXT NOT NULL)');
 db.prepare('INSERT INTO sample VALUES (?)').run('initial');
 db.close();
 await mkdir(join(dir,'sessions','project'),{recursive:true});
 await writeFile(join(dir,'sessions','project','conversation.jsonl'),JSON.stringify({role:'user',content:'persistent'})+'\n');
 await writeFile(join(dir,'models.json'),JSON.stringify({providers:{fixture:{baseUrl:'http://localhost:4567'}}}));
 await writeFile(join(dir,'auth.json'),'{"provider":"DONOTBACKUP"}');
 await writeFile(join(dir,'dominion-channel.key'),Buffer.alloc(32,0x51));
 return {dir,dbPath};
}
test('AES-GCM product+Pi backup restores SQLite, native sessions, models and channel key to safe staging only',async()=>{
 const {dir,dbPath}=await fixture();
 const backups=productBackups(dir,dbPath);
 try{
  const created=await backups.create({includePi:true});
  assert.equal(created.scope,'product-and-pi');
  assert.equal(created.nativeSessionsIncluded,true);
  assert.equal(created.piFileCount,2);
  assert.equal((await backups.list())[0].scope,'product-and-pi');
  await assert.rejects(()=>backups.restore({path:created.name,confirm:true}),{status:409});
  backups.setMaintenance(true);
  const done=await backups.restore({path:created.name,confirm:true});
  assert.equal(done.liveReplaced,false);
  assert.equal(done.nativeSessionsIncluded,true);
  const copy=new DatabaseSync(done.path,{readOnly:true});
  try{assert.equal(copy.prepare('SELECT value FROM sample').get().value,'initial')}finally{copy.close()}
  const staged=join(dir,'product-backups',done.path.split('/').at(-2),'pi-profile');
  assert.equal(await readFile(join(staged,'sessions','project','conversation.jsonl'),'utf8'),JSON.stringify({role:'user',content:'persistent'})+'\n');
  assert.ok((await readFile(join(staged,'models.json'),'utf8')).includes('fixture'));
  await assert.rejects(()=>lstat(join(staged,'auth.json')),{code:'ENOENT'});
  assert.deepEqual(await readFile(join(dir,'product-backups',done.path.split('/').at(-2),'dominion-channel.key')),Buffer.alloc(32,0x51));
  const live=new DatabaseSync(dbPath,{readOnly:true});try{assert.equal(live.prepare('SELECT value FROM sample').get().value,'initial')}finally{live.close()}
 }finally{await rm(dir,{recursive:true,force:true})}
});
test('legacy SQLite-only encrypted backup remains restore-compatible and fails closed on tamper',async()=>{
 const {dir,dbPath}=await fixture();const backups=productBackups(dir,dbPath);
 try{
  const first=await backups.create();
  assert.equal(first.scope,'product-sqlite');
  assert.equal(first.nativeSessionsIncluded,false);
  backups.setMaintenance(true);
  const recovered=await backups.restore({path:first.name,confirm:true});
  assert.equal(recovered.nativeSessionsIncluded,false);
  const bytes=await readFile(first.path);bytes[bytes.length-1]^=0xff;
  await writeFile(first.path,bytes);
  await assert.rejects(()=>backups.restore({path:first.name,confirm:true}),/백업 인증 실패/);
  await assert.rejects(()=>backups.create({includePi:'yes'}),{status:400});
 }finally{await rm(dir,{recursive:true,force:true})}
});
