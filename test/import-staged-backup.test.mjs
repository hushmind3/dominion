import {test} from 'node:test';
import assert from 'node:assert/strict';
import {DatabaseSync} from 'node:sqlite';
import {mkdtemp,rm,mkdir,writeFile,readFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {importStagedBackup} from '../scripts/import-staged-backup.mjs';

test('Pi/DOMINION offline migration restores actual stage to a new profile and refuses all overwrites',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-migration-'));
 const stage=join(dir,'product-backups','restored-abc123'),profile=join(stage,'pi-profile'),destination=join(dir,'fresh-pi');
 try{
  await mkdir(join(profile,'sessions','workspace'),{recursive:true});
  await writeFile(join(profile,'models.json'),'{"providers":{}}');
  await writeFile(join(profile,'sessions','workspace','native.jsonl'),'{"event":"hello"}\n');
  await writeFile(join(stage,'dominion-channel.key'),Buffer.alloc(32,23));
  const db=new DatabaseSync(join(stage,'dominion-product.sqlite'));
  db.exec('CREATE TABLE item(value TEXT)');db.prepare('INSERT INTO item VALUES (?)').run('keep');db.close();
  await assert.rejects(()=>importStagedBackup(stage,destination),/confirmation/);
  const result=await importStagedBackup(stage,destination,{confirm:true});
  assert.equal(result.liveReplaced,false);assert.equal(result.authImported,false);
  assert.equal(result.piFiles,2);
  assert.equal(await readFile(join(destination,'sessions','workspace','native.jsonl'),'utf8'),'{"event":"hello"}\n');
  const restored=new DatabaseSync(join(destination,'dominion-product.sqlite'),{readOnly:true});
  try{assert.equal(restored.prepare('SELECT value FROM item').get().value,'keep')}finally{restored.close()}
  assert.deepEqual(await readFile(join(destination,'dominion-channel.key')),Buffer.alloc(32,23));
  await assert.rejects(()=>importStagedBackup(stage,destination,{confirm:true}),{code:'EEXIST'});
  assert.equal(await readFile(join(destination,'models.json'),'utf8'),'{"providers":{}}');
 }finally{await rm(dir,{recursive:true,force:true})}
});
test('import rejects arbitrary folders rather than treating them as verified restore stages',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-migration-invalid-'));
 try{await assert.rejects(()=>importStagedBackup(dir,join(dir,'target'),{confirm:true}),/verified/)}
 finally{await rm(dir,{recursive:true,force:true})}
});
