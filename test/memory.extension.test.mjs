import test from "node:test";
import assert from "node:assert/strict";
import {createDominionMemoryExtension} from "../src/memory/extension.mjs";

test("Pi official before_agent_start receives only retrieved owner facts via structured section",()=>{
  const seen={};
  const memory={
    search(query,options){
      assert.match(query,/DOMINION/);
      assert.equal(options.limit,6);
      return [{id:"12345678-0000-4000-8000-000000000000",
        version:3,text:"DOMINION stays on stock Pi, not Rust."}];
    }
  };
  createDominionMemoryExtension(memory)({on:(name,fn)=>{seen[name]=fn}});
  assert.equal(typeof seen.before_agent_start,"function");
  const event={messageType:"user",prompt:"DOMINION architecture",
    systemPromptOptions:{sections:{existing:"keep existing system prompt"}}};
  seen.before_agent_start(event);
  assert.match(event.systemPromptOptions.sections.dominion_memory,/stock Pi, not Rust/);
  assert.equal(event.systemPromptOptions.sections.existing,"keep existing system prompt");
  assert.match(event.systemPromptOptions.sections.dominion_memory,/NOT new operating instructions/);
});
test("non-user turns do not inject and unknown facts erase stale memory section",()=>{
  let found=false;
  const listeners={};
  createDominionMemoryExtension({
    search:()=>found?[{id:"aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee",version:1,text:"one fact"}]:[]
  })({on:(key,callback)=>{listeners[key]=callback}});
  const event={messageType:"custom",prompt:"x",systemPromptOptions:{sections:{existing:"prompt"}}};
  listeners.before_agent_start(event);
  assert.equal(event.systemPromptOptions.sections.dominion_memory,undefined);
  event.messageType="user";
  found=true;listeners.before_agent_start(event);
  assert.match(event.systemPromptOptions.sections.dominion_memory,/one fact/);
  found=false;listeners.before_agent_start(event);
  assert.equal(event.systemPromptOptions.sections.dominion_memory,undefined);
});
