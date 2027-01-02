import {test} from 'node:test'
import assert from 'node:assert/strict'
import {definition,readDefinition,maxBytes} from '../src/utils/portableDefinition.ts'

for(const kind of ['assistant','skill']){
 const item={format:'dominion/v1',kind,name:'비서',instructions:'검토 후 작업하세요.'}
 test(kind+' round trip strips identity, routes, authority and private data',async()=>{
  const raw={...item,id:'existing',enabled:true,providerId:'p',model:'m',tools:['shell'],apiKey:'private',memory:'private',status:'active'}
  assert.deepEqual(await readDefinition(new File([JSON.stringify(raw)],'sample.json'),kind),item)
 })
 test(kind+' rejects invalid, mismatched, oversized and credential-bearing files',async()=>{
  for(const change of [{format:'v2'},{name:''},{instructions:42},{instructions:'Bearer abcdef1234567'},{kind:'unknown'}]){
   assert.throws(()=>definition({...item,...change},kind))
  }
  await assert.rejects(readDefinition(new File([' '.repeat(maxBytes+1)],'huge'),kind))
  await assert.rejects(readDefinition(new File(['{'],'broken'),kind))
 })
}
