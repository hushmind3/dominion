import test from 'node:test'
import assert from 'node:assert/strict'
import {SseFrameDecoder,sseSequence} from '../src/sseFrames.ts'

test('incremental SSE framing handles split UTF-8 and CRLF without losing event IDs',()=>{
 const text=': heartbeat\r\n\r\nid: 31\r\ndata: {"type":"record","label":"안녕하세요"}\r\n\r\n'
 const bytes=new TextEncoder().encode(text)
 const decoder=new TextDecoder()
 const parser=new SseFrameDecoder()
 const events=[]
 for(let i=0;i<bytes.length;i+=3)events.push(...parser.feed(decoder.decode(bytes.subarray(i,i+3),{stream:true})))
 assert.equal(events.length,1)
 assert.equal(events[0].id,'31')
 assert.deepEqual(JSON.parse(events[0].data),{type:'record',label:'안녕하세요'})
 assert.equal(sseSequence(events[0],JSON.parse(events[0].data)),31)
})

test('multi-line data and multiple frames can arrive together',()=>{
 const parser=new SseFrameDecoder()
 const first=parser.feed('id: 12\ndata: line1\ndata: line2\n\nid: 13\ndata: {"seq":13}\n\n')
 assert.deepEqual(first,[{id:'12',data:'line1\nline2'},{id:'13',data:'{"seq":13}'}])
 assert.equal(sseSequence({data:'x'}, {seq:14}),14)
 assert.equal(sseSequence({data:'x',id:'abc'}, {seq:15}),15)
 assert.equal(sseSequence({data:'x',id:'4.5'}, {}),null)
 assert.equal(sseSequence({data:'x',id:'999999999999999999'}, {}),null)
})

test('malformed IDs and oversized unframed events cannot poison the decoder',()=>{
 const parser=new SseFrameDecoder()
 assert.deepEqual(parser.feed('id: a\0b\ndata: first\n\n'),[{data:'first'}])
 const huge=new SseFrameDecoder()
 assert.throws(()=>huge.feed('x'.repeat(16*1024*1024+1)),RangeError)
})

test('SSE control events have no durable cursor ID',()=>{
 const decoder=new SseFrameDecoder()
 const frames=decoder.feed('data: {"type":"stream_resync","reason":"reset"}\n\n')
 assert.equal(frames.length,1)
 assert.equal(frames[0].id,undefined)
 assert.equal(sseSequence(frames[0],JSON.parse(frames[0].data)),null)
})
