import test from 'node:test'
import assert from 'node:assert/strict'
import {cachedAsync} from '../src/components/cachedAsync.ts'

test('100 mounted voice controls share one in-flight status request',async()=>{
 let resolve
 let calls=0
 let now=1
 const load=cachedAsync(()=>{calls++;return new Promise(done=>{resolve=done})},100,()=>now)
 const requests=Array.from({length:100},()=>load())
 await Promise.resolve()
 assert.equal(calls,1)
 resolve({whisper:true})
 const values=await Promise.all(requests)
 assert.equal(values.length,100)
 assert.ok(values.every(value=>value.whisper))
 assert.equal(calls,1)
 assert.deepEqual(await load(),{whisper:true})
 now=101
 const fresh=load()
 await Promise.resolve()
 assert.equal(calls,2)
 resolve({whisper:false})
 assert.deepEqual(await fresh,{whisper:false})
})

test('transient network failures do not become cached successes',async()=>{
 let attempts=0
 const load=cachedAsync(async()=>{
  if(++attempts===1)throw Error('offline')
  return {ready:true}
 })
 await assert.rejects(load(),/offline/)
 assert.deepEqual(await load(),{ready:true})
 assert.equal(attempts,2)
})

test('invalidation prevents in-flight stale status from overwriting newly installed engine',async()=>{
 let respondOld,respondNew
 let requests=0
 const load=cachedAsync(()=>{
  requests++
  return new Promise(resolve=>{
   if(requests===1)respondOld=resolve
   else respondNew=resolve
  })
 })
 const old=load()
 await Promise.resolve()
 assert.equal(requests,1)
 load.invalidate()
 const fresh=load()
 await Promise.resolve()
 assert.equal(requests,2)
 respondNew({piper:true})
 assert.deepEqual(await fresh,{piper:true})
 respondOld({piper:false})
 assert.deepEqual(await old,{piper:false})
 assert.deepEqual(await load(),{piper:true})
 assert.equal(requests,2)
})
