import test from 'node:test'
import assert from 'node:assert/strict'
import {routeWithTools} from '../src/conversationRouting.ts'
test('automatic mode delegates intent to the native runtime',()=>{
 assert.equal(routeWithTools('auto',true),true)
})
test('explicit agent mode retains tool permission',()=>{
 assert.equal(routeWithTools('agent',true),true)
})
test('conversation-only mode and disabled tools are authoritative',()=>{
 assert.equal(routeWithTools('chat',true),false)
 assert.equal(routeWithTools('auto',false),false)
 assert.equal(routeWithTools('agent',false),false)
})
