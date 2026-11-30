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


test('an unnumbered journal-reset control frame precedes restarted records',()=>{
 const frames=new SseFrameDecoder().feed(
  'data: {"type":"event_stream_reset","reason":"cursor_ahead_of_journal"}\n\n'+
  'id: 1\ndata: {"type":"record","seq":1}\n\n')
 assert.equal(JSON.parse(frames[0].data).type,'event_stream_reset')
 assert.equal(sseSequence(frames[0],JSON.parse(frames[0].data)),null)
 assert.equal(sseSequence(frames[1],JSON.parse(frames[1].data)),1)
})

test('a trimmed journal advertises safe cursor gaps for authoritative refresh',()=>{
 const parser=new SseFrameDecoder()
 const frames=parser.feed('id: 1899\ndata: {"seq":1899,"type":"record"}\n\nid: 1900\ndata: {"seq":1900,"type":"record"}\n\n')
 assert.equal(frames.length,2)
 assert.deepEqual(frames.map(f=>sseSequence(f,JSON.parse(f.data))),[1899,1900])
 assert.equal(sseSequence({id:'1901',data:'{}'}, {seq:2000}),1901)
})

test('SSE decoder supports CR-only delimiters and CRLF split at arbitrary chunk edges',()=>{
 const parser=new SseFrameDecoder()
 assert.deepEqual(parser.feed('id: 41\rdata: first\rdata: second\r\r'),[
  {id:'41',data:'first\nsecond'}
 ])
 assert.deepEqual(parser.feed('id: 42\r'),[])
 assert.deepEqual(parser.feed('\ndata: next\r'),[])
 assert.deepEqual(parser.feed('\n\r'),[{id:'42',data:'next'}])
 assert.deepEqual(parser.feed('\n'),[])
})

test('many data lines cannot bypass the per-frame memory limit',()=>{
 const parser=new SseFrameDecoder()
 const megabyte='data: '+ 'x'.repeat(1024*1024)+'\n'
 for(let i=0;i<15;i++)assert.deepEqual(parser.feed(megabyte),[])
 assert.throws(()=>{
  for(let i=0;i<3;i++)parser.feed(megabyte)
 },RangeError)
})
