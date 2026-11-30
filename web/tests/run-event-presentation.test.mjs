import test from 'node:test'
import assert from 'node:assert/strict'
import {formatRunEventDetail,safeRunEventValue} from '../src/runEventPresentation.ts'

test('event inspector masks credential keys while preserving tool evidence',()=>{
 const input={seq:12,type:'record',runRef:{executionId:'run-a'},record:{
  status:'completed',authorization:'Bearer secret-abc',apiKey:'sk-test',
  nested:{clientSecret:'supersecret',password:'p@ssw0rd',headers:{'x-api-key':'test-secret',Accept:'application/json'}}
 }}
 const output=formatRunEventDetail(input)
 assert.match(output,/"executionId": "run-a"/)
 assert.match(output,/"status": "completed"/)
 for(const secret of ['secret-abc','sk-test','supersecret','p@ssw0rd','test-secret'])assert.ok(!output.includes(secret))
 assert.match(output,/\[redacted\]/)
})

test('event inspector bounds large arrays and deeply nested content',()=>{
 const rows=Array.from({length:1000},(_,i)=>({n:i,content:'x'.repeat(3500)}))
 const value=safeRunEventValue({rows})
 assert.equal(value.rows.length,101)
 const rendered=formatRunEventDetail({rows})
 assert.ok(rendered.length<=24_020)
 assert.ok(rendered.includes('[truncated]'))
})
