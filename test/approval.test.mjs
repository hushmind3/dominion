import test from "node:test";
import assert from "node:assert/strict";
import {createApprovalGate} from "../src/approval.mjs";

test("Pi read/codemode need no host approval; mutating nested tools do",async()=>{
  const gate=createApprovalGate({sessionFor:id=>id==="conversation-1"?"general":null});
  assert.equal(gate.request({name:"read",arguments:{path:"foo"}},{conversationId:"conversation-1"},{}),undefined);
  assert.equal(gate.request({name:"codemode",arguments:{code:"print('a')"}},{conversationId:"conversation-1"},{}),undefined);
  const first=gate.request({name:"write",arguments:{path:"output.txt",content:"data"}},{conversationId:"conversation-1"},{});
  assert.equal(gate.list().length,1);
  const pending=gate.list()[0];
  assert.equal(pending.session,"general");
  assert.equal(pending.tool,"write");
  assert.match(pending.argumentsText,/output.txt/);
  assert.equal(gate.decide(pending.id,true),true);
  assert.equal(await first,undefined);
  assert.deepEqual(gate.list(),[]);
  const second=gate.request({name:"bash",arguments:{command:"whoami"}},{conversationId:"conversation-1"},{});
  const next=gate.list()[0];
  assert.equal(gate.decide(next.id,false),true);
  assert.match((await second).block,/denied/i);
  assert.equal(gate.decide(next.id,true),false);
  gate.close();
});
test("Pi approval times out closed, never defaults to allow",async()=>{
  const gate=createApprovalGate({timeoutMs:10});
  const answer=gate.request({name:"edit",arguments:{path:"x",oldText:"a",newText:"b"}},{conversationId:"other"},{});
  assert.match((await answer).block,/timed out/i);
  assert.deepEqual(gate.list(),[]);
  gate.close();
});
test("Close, abort and unreviewable tool arguments all block",async()=>{
  const gate=createApprovalGate();
  const controller=new AbortController();
  const task=gate.request({name:"powershell",arguments:{command:"Test"}},{conversationId:"other"},
    {abortSignal:controller.signal});
  controller.abort();
  assert.match((await task).block,/cancelled/i);
  assert.deepEqual(gate.list(),[]);
  assert.match(gate.request({name:"write",arguments:{content:"x".repeat(33000)}},
    {conversationId:"other"},{}).block,/too large/i);
  const pending=gate.request({name:"bash",arguments:{command:"echo hi"}},{conversationId:"other"},{});
  gate.close();
  assert.match((await pending).block,/closed/i);
  assert.match(gate.request({name:"bash",arguments:{}},{conversationId:"other"},{}).block,/closed/i);
});
