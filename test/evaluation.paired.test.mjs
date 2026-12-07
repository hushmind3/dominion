import {test} from 'node:test';
import assert from 'node:assert/strict';
import {validateModels,runPaired,compareReports,scoreModel} from '../scripts/evaluate-paired.mjs';

const examples=[{providerId:'fixture',model:'a',priceKrwPerMillion:{input:1000,cacheRead:100,cacheWrite:1000,output:2000}},{providerId:'fixture',model:'b'}];
const scenario=[{id:'evaluate',prompt:'Create file',checks:[{kind:'fileExists',path:'done.txt'}]}];
test('paired Pi judge requires a distinct model list, rejects invalid price rates and stays dry without tool effects',async()=>{
 assert.throws(()=>validateModels([examples[0],examples[0]]),/Duplicate/);
 assert.throws(()=>validateModels([examples[0],{providerId:'fixture',model:'b',priceKrwPerMillion:{input:1}}]),/KRW/);
 let calls=0;
 const result=await runPaired({models:examples,cases:scenario,allowEffects:false,run:async()=>{calls++;throw Error('must not call provider')}});
 assert.equal(calls,0);assert.equal(result.plannedCalls,2);assert.equal(result.dryRun,true);
});
test('independent paired judge counts oracle wins and unknown costs honestly',()=>{
 const a={results:[{id:'x',passed:true,elapsedMs:100,usage:{inputTokens:100,cacheReadTokens:200,cacheWriteTokens:0,outputTokens:50}},{id:'y',passed:false,elapsedMs:200,usage:{inputTokens:10,cacheReadTokens:0,cacheWriteTokens:0,outputTokens:1}}]};
 const b={results:[{id:'x',passed:false,elapsedMs:90,usage:null},{id:'y',passed:false,elapsedMs:100,usage:null}]};
 const scored=scoreModel(a,examples[0]);
 assert.equal(scored.passRate,.5);assert.equal(scored.providerUsageKnown,true);
 assert.equal(scored.costKrw,Number((110*1000/1e6+200*100/1e6+51*2000/1e6).toFixed(2)));
 const result=compareReports([a,b],examples);
 assert.equal(result.pairs[0].leftWins,1);assert.equal(result.pairs[0].rightWins,0);
 assert.equal(result.pairs[0].ties,1);assert.equal(result.models[1].costKrw,null);
 assert.equal(result.models[1].cacheHitRate,null);
 assert.throws(()=>compareReports([a,{results:[{id:'other',passed:true}]}],examples),/identical/);
});
test('live paired driver forwards one immutable case array and explicit native Pi model selection',async()=>{
 const calls=[];
 const result=await runPaired({models:examples,cases:scenario,allowEffects:true,run:async props=>{
  calls.push(props);
  return {runId:'id-'+calls.length,workspace:'/isolated-'+calls.length,results:[{id:'evaluate',passed:true,elapsedMs:1,usage:null}]};
 }});
 assert.equal(calls.length,2);
 assert.notEqual(calls[0].modelSelection.model,calls[1].modelSelection.model);
 assert.strictEqual(calls[0].cases,calls[1].cases);
 assert.equal(result.pairs[0].ties,1);
 assert.equal(result.models[0].costKrw,null);
});
