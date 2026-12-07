import {test} from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp,writeFile,symlink,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {fileFingerprint,conditionSpec} from '../src/product/condition-triggers.mjs';
import {openProductWork} from '../src/product/work.mjs';
async function wait(fn){for(let n=0;n<80;n++){const x=fn();if(x)return x;await delay(50)}throw Error('timeout')}
test('durable conditional Pi job stays queued until monitored bytes change then runs once',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-condition-'));
 await writeFile(join(dir,'config.json'),'original');
 let calls=0;
 const pi={cwd:async()=>dir,catalog:async()=>({agents:[],models:[]}),run:async props=>{calls++;await props.onSession('native-'+calls);return {sessionId:'native-'+calls,text:'observed',evidence:{complete:true,receipts:[]},tokens:1,calls:1}}};
 const work=openProductWork(join(dir,'job.sqlite'),pi);
 try{
  const input={prompt:'check modified config',workspaceDir:dir,toolsEnabled:false};
  await assert.rejects(()=>work.createJob({input,condition:{type:'file_changed',path:'config.json'}}),{status:400});
  const row=await work.createJob({input,condition:{type:'file_changed',path:'config.json'},confirmCondition:true});
  assert.equal(row.status,'queued');
  await delay(1200);assert.equal(calls,0);assert.equal(work.getJob(row.id).status,'queued');
  await writeFile(join(dir,'config.json'),'modified');
  const done=await wait(()=>work.getJob(row.id).status==='completed'&&work.getJob(row.id));
  assert.equal(done.conditionTriggeredAt!==undefined,true);
  assert.equal(calls,1);await delay(1200);assert.equal(calls,1);
 }finally{await work.close();await rm(dir,{recursive:true,force:true})}
});
test('file watcher forbids symlinks, traversal, opaque file changes and large files',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-watch-security-'));
 try{
  await writeFile(join(dir,'watched.txt'),'same');
  assert.equal(fileFingerprint(dir,'watched.txt'),fileFingerprint(dir,'watched.txt'));
  assert.throws(()=>conditionSpec(dir,{type:'file_changed',path:'../outside'},true));
  assert.throws(()=>fileFingerprint(dir,'watched.txt/other'));
  await symlink(join(dir,'watched.txt'),join(dir,'link'));
  assert.throws(()=>fileFingerprint(dir,'link'),/일반 파일/);
  await writeFile(join(dir,'big.txt'),Buffer.alloc(1024*1024+1));
  assert.throws(()=>fileFingerprint(dir,'big.txt'),/1MiB/);
 }finally{await rm(dir,{recursive:true,force:true})}
});
