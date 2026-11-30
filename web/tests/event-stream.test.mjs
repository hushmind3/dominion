import test from 'node:test'
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import {fileURLToPath} from 'node:url'
import ts from 'typescript'
import {SseFrameDecoder,sseSequence} from '../src/sseFrames.ts'

const file=fileURLToPath(new URL('../src/eventStream.ts',import.meta.url))
const output=ts.transpileModule(readFileSync(file,'utf8'),{
 compilerOptions:{module:ts.ModuleKind.CommonJS,target:ts.ScriptTarget.ES2022}
}).outputText
const pause=ms=>new Promise(resolve=>setTimeout(resolve,ms))
async function until(predicate,description){
 for(let i=0;i<100;i++){if(predicate())return;await pause(5)}
 assert.fail('Timed out waiting for '+description)
}
function fixture(fetcher){
 const window=new EventTarget()
 window.setTimeout=(fn,delay)=>setTimeout(fn,Math.min(delay,15))
 window.clearTimeout=clearTimeout
 const records=[]
 const apiFetch=async(url,init)=>{
  const response=await fetcher(url,init,records.length)
  records.push({url,init})
  return response
 }
 const exports={}
 const make=new Function('require','exports','window',output)
 make(name=>{
  if(name==='./api/transport')return {apiFetch}
  if(name==='./sseFrames')return {SseFrameDecoder,sseSequence}
  throw Error('Unexpected import: '+name)
 },exports,window)
 return {subscribe:exports.subscribeDominionEvents,window,records}
}
function streamEntry(url,init){
 const entry={url,init,closed:false}
 const stream=new ReadableStream({
  start(controller){
   entry.controller=controller
   init.signal.addEventListener('abort',()=>{
    try{controller.error(new DOMException('aborted','AbortError'))}catch{}
   },{once:true})
  },
  cancel(){entry.closed=true}
 })
 entry.write=text=>entry.controller.enqueue(new TextEncoder().encode(text))
 entry.end=()=>entry.controller.close()
 entry.response=new Response(stream,{headers:{'Content-Type':'text/event-stream; charset=utf-8'}})
 return entry
}
test('durable stream replays exact cursor and drops duplicate events',async t=>{
 const entries=[]
 const bridge=fixture(async(url,init)=>{
  const item=streamEntry(url,init);entries.push(item);return item.response
 })
 const messages=[],connected=[],disconnected=[]
 const stop=bridge.subscribe(event=>messages.push(event.seq),{
  onConnected:reconnected=>connected.push(reconnected),
  onDisconnected:()=>disconnected.push(true)
 })
 t.after(stop)
 await until(()=>entries.length===1,'first stream')
 assert.equal(entries[0].url,'/api/events?after=latest')
 entries[0].write('data: {"type":"event_stream_cursor","seq":0}\\n\\n')
 entries[0].write('id: 1\ndata: {"type":"record","seq":1}\n\n')
 entries[0].write('id: 1\ndata: {"type":"record","seq":1}\n\n')
 await until(()=>messages.length===1,'first event')
 entries[0].end()
 await until(()=>entries.length===2,'reconnect')
 assert.equal(entries[1].url,'/api/events?after=1')
 entries[1].write('id: 1\ndata: {"seq":1}\n\nid: 2\ndata: {"seq":2}\n\n')
 await until(()=>messages.length===2,'replayed event')
 assert.deepEqual(messages,[1,2])
 assert.deepEqual(connected,[false,true])
 assert.equal(disconnected.length,1)
})
test('server reset control permits lower sequence numbers after database restore',async t=>{
 const entries=[],messages=[],gaps=[]
 const bridge=fixture(async(url,init)=>{const entry=streamEntry(url,init);entries.push(entry);return entry.response})
 const stop=bridge.subscribe(event=>messages.push(event.seq),{onGap:()=>gaps.push(true)})
 t.after(stop)
 await until(()=>entries.length===1,'first stream')
 assert.equal(entries[0].url,'/api/events?after=latest')
 entries[0].write('data: {"type":"event_stream_cursor","seq":49}\\n\\n')
 entries[0].write('id: 50\ndata: {"type":"record","seq":50}\n\n')
 await until(()=>messages.length===1,'high sequence')
 entries[0].end()
 await until(()=>entries.length===2,'reconnect')
 assert.equal(entries[1].url,'/api/events?after=50')
 entries[1].write('data: {"type":"event_stream_reset","reason":"cursor_ahead_of_journal"}\n\nid: 1\ndata: {"type":"record","seq":1}\n\n')
 await until(()=>messages.length===2,'reset replay')
 assert.deepEqual(messages,[50,1])
 assert.equal(gaps.length,1)
})
test('token change resets cursor, replaces stream immediately and ignores stale response',async t=>{
 let firstResolve
 const entries=[],messages=[],gaps=[]
 let count=0
 const bridge=fixture(async(url,init)=>{
  const entry=streamEntry(url,init);entries.push(entry)
  if(count++===0)return new Promise(resolve=>{firstResolve=()=>resolve(entry.response)})
  return entry.response
 })
 const stop=bridge.subscribe(event=>messages.push(event.seq),{onGap:()=>gaps.push(true)})
 t.after(stop)
 await until(()=>entries.length===1,'pending initial fetch')
 bridge.window.dispatchEvent(new Event('dominion-auth-changed'))
 await until(()=>entries.length===2,'new auth stream')
 assert.equal(entries[1].url,'/api/events?after=latest')
 firstResolve()
 entries[1].write('data: {"type":"event_stream_cursor","seq":0}\\n\\n')
 entries[1].write('id: 1\ndata: {"type":"record","seq":1}\n\n')
 await until(()=>messages.length===1,'new owner event')
 assert.deepEqual(messages,[1])
 assert.equal(gaps.length,1)
 assert.equal(entries.length,2,'stale response must not schedule a retry')
})
