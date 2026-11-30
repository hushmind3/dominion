import test from 'node:test'
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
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

test('redacts native tokens and embedded bearer credentials',()=>{
 const input=JSON.parse('{"token":"t0p-secret","authToken":"local-dev-secret","X-Dominion-Token":"native-secret","headersRaw":"Authorization: Bearer abc123.key+value","tokenCount":112}')
 const rendered=formatRunEventDetail(input)
 for(const secret of ['t0p-secret','local-dev-secret','native-secret','abc123.key+value'])
  assert.ok(!rendered.includes(secret))
 assert.match(rendered, /"tokenCount": 112/)
 assert.match(rendered, /\[redacted\]/)
})

test('JSON __proto__ key neither pollutes prototypes nor disappears',()=>{
 const event=JSON.parse('{"__proto__":{"isAdmin":true},"seq":9,"record":{"token":"secret"}}')
 const safe=safeRunEventValue(event)
 assert.equal({}.isAdmin,undefined)
 assert.equal(Object.getPrototypeOf(safe),null)
 assert.match(JSON.stringify(safe), /__proto__/)
})

test('operations page reuses redacted bounded journal formatter instead of raw tool receipt serialization',()=>{
 const operations=readFileSync(new URL('../src/pages/Operations.tsx',import.meta.url),'utf8')
 assert.match(operations,/formatRunEventDetail\(\{arguments:operation\.arguments,result:operation\.result,error:operation\.error\}\)/)
 assert.doesNotMatch(operations,/JSON\.stringify\(\{arguments:operation\.arguments/)
 const raw={arguments:{authorization:'Bearer unsafe-owner-token',apiKey:'unsafe-key'},
  result:{password:'unsafe-password',headers:{'x-api-key':'unsafe-api-key'}}}
 const rendered=formatRunEventDetail(raw)
 for(const value of ['unsafe-owner-token','unsafe-key','unsafe-password','unsafe-api-key'])
  assert.equal(rendered.includes(value),false)
})

test('all approval surfaces redact dangerous arguments in chat, rooms and background activity',()=>{
 const read=(path)=>readFileSync(new URL(path,import.meta.url),'utf8')
 for(const path of ['../src/pages/Chat.tsx','../src/pages/Rooms.tsx','../src/components/PendingApprovalsPanel.tsx']){
  const source=read(path)
  assert.match(source,/formatRunEventDetail\(approval\.args|formatRunEventDetail\(\{arguments:item\.args/)
  assert.doesNotMatch(source,/JSON\.stringify\(approval\.args/)
 }
})

test('approval and shell command strings never display embedded inline API credentials',()=>{
 const input={
  tool:'shell_exec',
  args:{
   command:'curl -H "x-api-key: REMOTE123" --password "PASSPHRASE77" https://owner:URLPASSWORD@api.example.org/?token=URLSECRET&mode=json',
   request:'Authorization: Basic YWxhZGRpbjpvcGVuc2VzYW1l',
   path:'tooling/api_key=QUERYSECRET'
  },
  receipt:{
   detail:'password = INLINEPASS',
   auth:'Authorization: Bearer ABCDEF.key+value'
  }
 }
 const result=formatRunEventDetail(input)
 for(const secret of ['REMOTE123','PASSPHRASE77','URLPASSWORD','URLSECRET','QUERYSECRET','INLINEPASS','YWxhZGRpbjpvcGVuc2VzYW1l','ABCDEF.key+value'])
  assert.ok(!result.includes(secret),'exposed inline credential: '+secret)
 assert.match(result,/\[redacted\]/)
 assert.match(result,/\[redacted\]/)
 assert.match(result,/mode=json/,'redaction should preserve nonsecret evidence')
})

test('inline redaction preserves innocuous token usage and tool output',()=>{
 const raw={
  tokenCount:125,
  command:'curl https://example.com/status',
  output:'task completed 5 files; tokenCount=125'
 }
 const result=safeRunEventValue(raw)
 assert.equal(result.tokenCount,125)
 assert.equal(result.command,raw.command)
 assert.equal(result.output,raw.output)
})

test('credential placeholder redaction is idempotent on repeated formatting',()=>{
 const raw='Authorization: Bearer CREDENTIAL123'
 const once=formatRunEventDetail({message:raw})
 const twice=formatRunEventDetail({message:once})
 assert.ok(!once.includes('CREDENTIAL123'))
 assert.ok(!twice.includes('CREDENTIAL123'))
 assert.equal(once.includes('[redacted]]'),false)
 assert.equal(twice.includes('[redacted]]'),false)
})
