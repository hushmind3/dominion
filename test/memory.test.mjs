import test from "node:test";
import assert from "node:assert/strict";
import { makeMemoryExtension, retrieveMemories } from "../src/memory.mjs";

test("Korean and English memory search ranks relevant pinned facts",()=>{
  const items=[
    {id:"1",text:"삼성전자 우선주 배당 기준일과 주가를 기록"},
    {id:"2",text:"Python source compilation uses Pi Native tools"},
    {id:"3",text:"과제 결과는 실제 파일로 검증"}
  ];
  assert.equal(retrieveMemories(items,"삼성전자 배당",5)[0].id,"1");
  assert.equal(retrieveMemories(items,"Python Pi",5)[0].id,"2");
  assert.deepEqual(retrieveMemories(items,"없는기억단어",5),[]);
});
test("Pi-memory extension records, searches, de-duplicates and forgets in one session doc",async()=>{
  const extension=makeMemoryExtension();
  const handlers=Object.fromEntries(extension.tools.map(tool=>[tool.name,tool]));
  const doc={items:[]};
  const api={
    async commit(fn){return fn({doc:async()=>doc});},
    async snapshot(){return doc;}
  };
  const context={};
  const newRecord=await handlers.remember.execute({text:"Owner confirmed: build on Pi Durable"},api,context);
  assert.match(newRecord.output[0].text,/stored/);
  assert.equal(doc.items.length,1);
  await handlers.remember.execute({text:"Owner confirmed: build on Pi Durable"},api,context);
  assert.equal(doc.items.length,1,"Replay-safe memory writes deduplicate identical records");
  const found=await handlers.memory_search.execute({query:"Pi Durable"},api,context);
  assert.match(found.output[0].text,/Owner confirmed/);
  const block=await extension.sections[0].render({read:api},context);
  assert.match(block,/Owner confirmed/);
  const erased=await handlers.forget_memory.execute({id:doc.items[0].id},api,context);
  assert.match(erased.output[0].text,/removed/);
  assert.deepEqual(doc.items,[]);
});
