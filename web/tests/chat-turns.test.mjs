import {test} from 'node:test'
import assert from 'node:assert/strict'
import {groupChatTurns,chatTurnText} from '../src/utils/chatTurns.ts'
const msg=(id,role,extra={})=>({id,role,session_id:'s',content:id,created_at:'',...extra})
test('one execution displays one answer and retains every public tool step',()=>{
 const rows=[msg('owner','user'),msg('read','assistant',{metadata:{executionId:'run'},tool_calls:[{id:'r'}]}),msg('receipt','tool'),msg('write','assistant',{metadata:{executionId:'run'},tool_calls:[{id:'w'}]}),msg('answer','assistant',{metadata:{executionId:'run'}})]
 const copy=JSON.stringify(rows),turns=groupChatTurns(rows)
 assert.equal(turns.length,2)
 assert.equal(turns[1].message.id,'answer')
 assert.equal(turns[1].id,groupChatTurns(rows.slice(0,3))[1].id,'streaming completion keeps the same rendered identity')
 assert.equal(chatTurnText(turns[1].message,turns[1].steps),'read\n\nwrite\n\nanswer')
 assert.deepEqual(turns[1].steps.map(m=>m.id),['read','write'])
 assert.equal(JSON.stringify(rows),copy,'presentation cannot modify or delete history')
})
test('owner boundaries, different agents and legacy messages never merge',()=>{
 const rows=[msg('a','assistant',{agent_id:'a',metadata:{executionId:'run'}}),msg('b','assistant',{agent_id:'b',metadata:{executionId:'run'}}),msg('u','user'),msg('c','assistant',{metadata:{executionId:'run'}}),msg('old1','assistant'),msg('old2','assistant')]
 assert.equal(groupChatTurns(rows).length,rows.length)
})
test('an unfinished execution keeps its tool steps without inventing an answer',()=>{
 const row=msg('pending','assistant',{metadata:{executionId:'run'},tool_calls:[{id:'r'}]})
 const turns=groupChatTurns([row]);assert.equal(turns[0].message,row);assert.equal(turns[0].steps.length,1)
})
