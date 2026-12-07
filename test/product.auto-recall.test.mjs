import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {openProductMemory} from '../src/product/memory.mjs';
import {automaticRecall} from '../src/product/auto-recall.mjs';
test('native Pi memory context selects only relevant confirmed facts and skips already injected revisions',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-auto-recall-'));const db=openProductMemory(join(dir,'memory.sqlite'));
 try{
  const a=db.add({text:'DOMINION 프로젝트의 코딩 에이전트 엔진은 Pi를 사용한다',scope:'shared'});
  db.add({text:'팀은 비용을 최소화하는 전략을 선호한다',scope:'shared'});
  const scope=db.sessionScope('s1');const first=automaticRecall(db,'Pi 엔진을 다시 확인해줘',scope);
  assert.ok(first?.ids.includes(a.id));assert.equal(first.content.includes('팀은 비용'),false);
  assert.equal(automaticRecall(db,'Pi 엔진',scope,new Set(first.ids)),null);
  const corrected=db.revise(a.id,{text:'DOMINION 프로젝트의 코딩 에이전트 엔진은 순정 Pi 1.8.0이다'});
  const newer=automaticRecall(db,'Pi 엔진',scope,new Set(first.ids));assert.ok(newer?.ids.includes(corrected.id));assert.equal(newer?.content.includes(a.text),false);
 }finally{db.close();await rm(dir,{recursive:true,force:true})}
});
test('automatic recall does not expose another session or group facts and ignores credentials',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-auto-scope-'));const db=openProductMemory(join(dir,'memory.sqlite'));
 try{
  db.add({text:'비공개 작업 모델은 Qwen을 사용한다',scope:'session',sessionId:'private'});
  assert.equal(automaticRecall(db,'Qwen 작업',db.sessionScope('other')),null);
  assert.ok(automaticRecall(db,'Qwen 작업',db.sessionScope('private')));
  assert.equal(automaticRecall(db,'Qwen 작업',{partitionKey:'["room","x"]',sessionId:'private'}),null);
  assert.equal(automaticRecall(db,'api_key=sk-abcdefghijklmnop',db.sessionScope('private')),null);
  assert.equal(automaticRecall(db,'\u200b'.repeat(401),db.sessionScope('private')),null);
 }finally{db.close();await rm(dir,{recursive:true,force:true})}
});
