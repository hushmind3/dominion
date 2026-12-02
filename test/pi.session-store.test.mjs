import test from "node:test";
import assert from "node:assert/strict";
import {mkdtemp,rm} from "node:fs/promises";
import {tmpdir} from "node:os";
import {join} from "node:path";
import {createSessionStore} from "../src/pi/session-store.mjs";

test("Stock Pi session adapter opens once, fans out native events and disposes on close",async()=>{
  const data=await mkdtemp(join(tmpdir(),"dominion-stock-pi-test-"));
  let opened=0,aborted=0,disposed=0,unsubscribed=0,onEvent;
  const pi={
    isIdle:true,
    subscribe(fn){onEvent=fn;return()=>{unsubscribed++}},
    abort:async()=>{aborted++},
    dispose:()=>{disposed++}
  };
  const config={sessionDir:data,workspace:data,enableActions:false};
  const store=createSessionStore(config,{
    factory:async(_config,id,modelRuntime)=>{
      opened++;
      assert.equal(id,"general");
      assert.equal(modelRuntime.fake,true);
      return {session:pi,resourceLoader:{}};
    },
    models:async()=>({fake:true})
  });
  try{
    const [first,second]=await Promise.all([store.open("general"),store.open("general")]);
    assert.equal(first,second);
    assert.equal(opened,1);
    assert.deepEqual(await store.list(),["general"]);
    const received=[];
    first.listeners.add(data=>received.push(data));
    onEvent({type:"tool_execution_end",toolName:"edit",isError:false});
    assert.deepEqual(received[0],{type:"tool_execution_end",session:"general",
      tool:"edit",toolCallId:undefined,isError:false});
    assert.rejects(store.open("../leak"),/Invalid/);
  }finally{await store.close();await rm(data,{recursive:true,force:true});}
  assert.equal(aborted,1);
  assert.equal(disposed,1);
  assert.equal(unsubscribed,1);
  await assert.rejects(store.open("general"),/closing/);
});
