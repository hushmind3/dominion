import test from 'node:test'
import assert from 'node:assert/strict'
import {EventEmitter,once} from 'node:events'
import {makeServer} from './http.mjs'

test('compact delegates to official RPC and only acknowledges acceptance',async()=>{
 const rpc=new EventEmitter(),calls=[]
 rpc.call=async(method,params)=>{calls.push([method,params]);if(method==='thread/resume')return {thread:{id:'a'}};if(method==='thread/compact/start')return {};throw Error(method)}
 const server=makeServer(rpc,{webRoot:process.cwd(),cwd:process.cwd(),port:4321})
 server.listen(0,'127.0.0.1');await once(server,'listening')
 try{
  const response=await fetch('http://127.0.0.1:'+server.address().port+'/api/sessions/a/compact',{method:'POST',headers:{host:'127.0.0.1:4321','content-type':'application/json'},body:'{}'})
  assert.equal(response.status,202)
  assert.deepEqual(await response.json(),{accepted:true})
  assert.deepEqual(calls,[['thread/resume',{threadId:'a',excludeTurns:true}],['thread/compact/start',{threadId:'a'}]])
 }finally{await new Promise(resolve=>server.close(resolve))}
})
