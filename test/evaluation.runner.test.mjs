import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp,writeFile,symlink,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {validateCases,acceptanceCriteria,verifyArtifact,nativeUsage,evaluate} from '../scripts/evaluate.mjs';
test('native Pi product acceptance and safe dry-run',async()=>{
 const cases=[{id:'create_config',prompt:'write',checks:[{kind:'jsonFieldEquals',path:'config.json',field:'runtime',equals:'pi'}]}];
 assert.equal(validateCases(cases).length,1);
 assert.deepEqual(acceptanceCriteria(cases[0].checks),[{type:'file_exists',path:'config.json'}]);
 assert.throws(()=>validateCases([{...cases[0],checks:[{kind:'fileExists',path:'../escape'}]}]),/Invalid/);
 assert.equal((await evaluate({cases,allowEffects:false})).caseCount,1);
});
test('independent file oracle and strict cache usage',async()=>{
 const root=await mkdtemp(join(tmpdir(),'dominion-eval-test-'));
 try{
  await writeFile(join(root,'config.json'),'{"runtime":"pi","version":1}');
  assert.equal((await verifyArtifact(root,{kind:'jsonFieldEquals',path:'config.json',field:'version',equals:1})).ok,true);
  assert.equal((await verifyArtifact(root,{kind:'jsonFieldEquals',path:'config.json',field:'version',equals:2})).ok,false);
  await symlink(join(root,'config.json'),join(root,'link'));
  assert.equal((await verifyArtifact(root,{kind:'fileExists',path:'link'})).ok,false);
  assert.equal((await verifyArtifact(root,{kind:'fileAbsent',path:'none'})).ok,true);
 }finally{await rm(root,{recursive:true,force:true})}
 assert.equal(nativeUsage({context:{messages:[{role:'assistant',usage:{input:100,output:10,cacheRead:900,cacheWrite:0}}]}}).cacheHitRate,.9);
 assert.equal(nativeUsage({context:{messages:[{role:'assistant',usage:{input:100,output:10}}]}}).cacheHitRate,null);
});
