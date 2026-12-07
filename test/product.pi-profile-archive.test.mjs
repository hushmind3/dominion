import {test} from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp,writeFile,readFile,mkdir,symlink,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {capturePiProfile,stagePiProfile} from '../src/product/pi-profile-archive.mjs';
test('Pi profile encrypted-backup payload includes exact sessions/models but never auth',async()=>{
 const root=await mkdtemp(join(tmpdir(),'dominion-profile-capture-'));
 try{
  await mkdir(join(root,'sessions','x'),{recursive:true});
  await mkdir(join(root,'agents'),{recursive:true});
  await writeFile(join(root,'sessions','x','sample.jsonl'),'{"role":"user","content":"hello"}\n');
  await writeFile(join(root,'models.json'),'{"providers":{"fixture":{"apiKey":"sensitive"}}}');
  await writeFile(join(root,'auth.json'),'{"apiKey":"NEVER_EXPORT"}');
  await writeFile(join(root,'agents','developer.md'),'---\nname: developer\n---');
  const bundle=await capturePiProfile(root);
  assert.equal(bundle.fileCount,3);
  assert.equal(bundle.authIncluded,false);
  assert.ok(!JSON.stringify(bundle).includes('NEVER_EXPORT'));
  const restored=join(root,'restored');await mkdir(restored);
  assert.deepEqual(await stagePiProfile(restored,bundle),{count:3,bytes:bundle.bytes,authIncluded:false});
  assert.equal(await readFile(join(restored,'sessions','x','sample.jsonl'),'utf8'),'{"role":"user","content":"hello"}\n');
  assert.equal(await readFile(join(restored,'models.json'),'utf8'),'{"providers":{"fixture":{"apiKey":"sensitive"}}}');
  await assert.rejects(()=>stagePiProfile(restored,bundle));
 }finally{await rm(root,{recursive:true,force:true})}
});
test('Pi backup refuses symlinks, traversal, tampering and dupes',async()=>{
 const root=await mkdtemp(join(tmpdir(),'dominion-profile-security-'));
 try{
  await mkdir(join(root,'sessions'));
  await writeFile(join(root,'models.json'),'safe');
  await symlink(join(root,'models.json'),join(root,'sessions','bad.jsonl'));
  await assert.rejects(()=>capturePiProfile(root),/심볼릭/);
  await rm(join(root,'sessions','bad.jsonl'));
  const bundle=await capturePiProfile(root);
  const restore=join(root,'restore');await mkdir(restore);
  const bad={...bundle,files:[{...bundle.files[0],path:'sessions/../../auth.json'}]};
  await assert.rejects(()=>stagePiProfile(restore,bad),/경로/);
  const tampered={...bundle,files:[{...bundle.files[0],data:Buffer.from('evil').toString('base64')}]};
  await assert.rejects(()=>stagePiProfile(restore,tampered),/무결성/);
  const duplicate={...bundle,fileCount:2,bytes:bundle.bytes*2,files:[bundle.files[0],bundle.files[0]]};
  await assert.rejects(()=>stagePiProfile(restore,duplicate),/메타데이터/);
 }finally{await rm(root,{recursive:true,force:true})}
});
