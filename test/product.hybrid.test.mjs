import {test} from 'node:test'
import assert from 'node:assert/strict'
import {hybridScores,decodeVectors,rerankSlots} from '../src/product/hybrid-retrieval.mjs'
import {openProductMemory} from '../src/product/memory.mjs'
import {mkdtemp,rm} from 'node:fs/promises'
import {tmpdir} from 'node:os'
import {join} from 'node:path'
test('hybrid local batch, Korean fallback and bounded reranking',async()=>{
 const q='데이터베이스 연결 설정',docs=['데이터 베이스 연결 복구','산책 경로']
 const fallback=await hybridScores(q,docs,{model:''});assert.ok(fallback.scores[0]>fallback.scores[1])
 const fetcher=async(url,options)=>{assert.equal(url,'http://127.0.0.1:11434/api/embed');assert.equal(options.redirect,'error');return new Response(JSON.stringify({embeddings:[[1,0],[1,0],[0,1]]}))}
 const result=await hybridScores(q,docs,{model:'fixture-hybrid',fetcher});assert.ok(result.method.startsWith('local-embedding'));assert.ok(result.scores[0]>result.scores[1])
 assert.equal(decodeVectors({embeddings:[[1],[1,2]]},2),null)
 assert.equal(rerankSlots({results:[{index:0,score:1},{index:0,score:2}]},[0,1],[.6,.5]),null)
 assert.deepEqual(rerankSlots({results:[{index:1,score:1},{index:0,score:0}]},[0,1],[.6,.5,.2]),[.5,.6,.2])
})
test('hybrid recall scope and idempotent delivery counters',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-hybrid-')),db=openProductMemory(join(dir,'db.sqlite'))
 try{
  const r=db.add({text:'데이터베이스 연결 설정',scope:'session',sessionId:'a'})
  assert.equal((await db.searchHybrid('데이터베이스 연결',{sessionId:'b'},8,{model:''})).length,0)
  const rows=await db.searchHybrid('데이터베이스 연결',{sessionId:'a'},8,{model:''});assert.equal(rows[0].id,r.id)
  assert.equal(db.recordContextUse([r.id],{sessionId:'a'},'receipt-a'),1)
  assert.equal(db.recordContextUse([r.id],{sessionId:'a'},'receipt-a'),0)
  assert.equal(db.list()[0].uses,1);assert.equal(db.maintenance().deleted,0)
 }finally{db.close();await rm(dir,{recursive:true,force:true})}
})
