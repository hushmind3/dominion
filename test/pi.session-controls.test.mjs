import test from "node:test";
import assert from "node:assert/strict";
import {setThinking,compact,reload,sessionTree,navigate} from "../src/pi/session-controls.mjs";

test("Native Pi controls call Pi methods without implementing own algorithms",async()=>{
  const called=[];
  const state={working:false,session:{
    isIdle:true,thinkingLevel:"low",
    getAvailableThinkingLevels:()=>["off","low","high"],
    setThinkingLevel:l=>called.push("think:"+l),
    compact:async()=>{called.push("compact")},
    reload:async()=>{called.push("reload")},
    getSessionStats:()=>({totalMessages:2}),
    getActiveToolNames:()=>["read"],
    navigateTree:async id=>{called.push("navigate:"+id);return {cancelled:false}},
    sessionManager:{
      getTree:()=>[{entry:{id:"a",parentId:null,type:"message",timestamp:"2026-12-02"},children:[]}],
      getLeafId:()=>"a"
    }
  }};
  assert.deepEqual(setThinking(state,"high").available,["off","low","high"]);
  assert.equal((await compact(state)).status,"compacted");
  assert.equal((await reload(state)).activeTools[0],"read");
  assert.equal(sessionTree(state).nodes.length,1);
  assert.equal((await navigate(state,"a")).status,"navigated");
  assert.deepEqual(called,["think:high","compact","reload","navigate:a"]);
});
test("Busy Pi session blocks mutation and invalid levels",async()=>{
  const state={working:true,session:{isIdle:true,getAvailableThinkingLevels:()=>["off"],setThinkingLevel:()=>{}}};
  assert.throws(()=>setThinking(state,"off"),/busy/);
  state.working=false;
  assert.throws(()=>setThinking(state,"x"),/Unsupported/);
  assert.rejects(compact({working:true,session:{isIdle:false}}),/busy/);
});
