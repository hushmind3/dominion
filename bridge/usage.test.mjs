import test from 'node:test'
import assert from 'node:assert/strict'
import {EventEmitter,once} from 'node:events'
import {makeServer} from './http.mjs'

test('official usage notification is projected without estimates or cross-thread leakage',async()=>{
 const rpc=new EventEmitter()
 const probe=makeServer(rpc,{webRoot:process.cwd(),cwd:process.cwd()})
 probe.listen(0,'127.0.0.1')
 await once(probe,'listening')
 const port=probe.address().port
 await new Promise(resolve=>probe.close(resolve))
 const server=makeServer(rpc,{webRoot:process.cwd(),cwd:process.cwd(),port})
 server.listen(port,'127.0.0.1')
 await once(server,'listening')
 try {
  const url=id=>'http://127.0.0.1:'+port+'/api/sessions/'+id+'/usage'
  assert.equal((await fetch(url('a'))).status,503)
  const total={totalTokens:1200,inputTokens:1000,cachedInputTokens:900,cacheWriteInputTokens:20,outputTokens:200,reasoningOutputTokens:50}
  const last={totalTokens:120,inputTokens:100,cachedInputTokens:90,cacheWriteInputTokens:2,outputTokens:20,reasoningOutputTokens:5}
  const tokenUsage={total,last,modelContextWindow:128000}
  rpc.emit('notification',{method:'thread/tokenUsage/updated',params:{threadId:'a',turnId:'t1',tokenUsage}})
  const res=await fetch(url('a'))
  assert.equal(res.status,200)
  assert.deepEqual(await res.json(),{totalTokens:1200,codexUsage:tokenUsage})
  assert.equal((await fetch(url('b'))).status,503)
  const next={...tokenUsage,last:{...last,cachedInputTokens:0},total:{...total,cachedInputTokens:0}}
  rpc.emit('notification',{method:'thread/tokenUsage/updated',params:{threadId:'a',turnId:'t2',tokenUsage:next}})
  assert.deepEqual((await (await fetch(url('a'))).json()).codexUsage,next)
 } finally {await new Promise(resolve=>server.close(resolve))}
})
