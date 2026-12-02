import test from "node:test";
import assert from "node:assert/strict";
import {mkdtemp,rm} from "node:fs/promises";
import {tmpdir} from "node:os";
import {join} from "node:path";
import {openMemoryStore} from "../src/memory/store.mjs";

test("owner-confirmed memory: persistent, searchable, corrected with revisions and deleted permanently",async()=>{
  const dir=await mkdtemp(join(tmpdir(),"dominion-pi-memory-"));
  const path=join(dir,"memory.sqlite");
  let mem;
  try{
    mem=openMemoryStore(path);
    const saved=mem.add({text:"도미니온은 순정 Pi 하네스를 사용합니다",
      importance:3,sourceSession:"general",sourceEntry:"entry-42"});
    assert.ok(saved.id);
    assert.equal(saved.importance,3);
    assert.equal(saved.sourceSession,"general");
    assert.equal(mem.list().length,1);
    const matched=mem.search("도미니온 Pi",{limit:8});
    assert.ok(matched.some(x=>x.id===saved.id),"Korean + ASCII facts must be retrievable");
    const fixed=mem.update(saved.id,{text:"도미니온은 순정 Pi SDK 1.7 하네스입니다"});
    assert.equal(fixed.version,2);
    assert.equal(mem.revisions(saved.id).length,1);
    mem.close();mem=null;
    mem=openMemoryStore(path);
    assert.equal(mem.find(saved.id).text,fixed.text,"Facts persist through restart");
    assert.equal(mem.revisions(saved.id)[0].version,1);
    assert.equal(mem.search("도미니온 SDK",{limit:8})[0].id,saved.id);
    const deleted=mem.remove(saved.id);
    assert.equal(deleted.deleted,true);
    assert.equal(mem.find(saved.id),null);
    assert.deepEqual(mem.revisions(saved.id),[]);
    assert.deepEqual(mem.search("도미니온",{limit:8}),[],"Removed facts leave no FTS hits");
  }finally{mem?.close();await rm(dir,{recursive:true,force:true});}
});

test("memory rejects invalid facts, source metadata and mutation",async()=>{
  const dir=await mkdtemp(join(tmpdir(),"dominion-memory-validate-"));
  const mem=openMemoryStore(join(dir,"memory.sqlite"));
  try{
    assert.throws(()=>mem.add({text:""}),/1–2400/);
    assert.throws(()=>mem.add({text:"okay",sourceSession:"../escape"}),/source session/);
    assert.throws(()=>mem.add({text:"okay",importance:10}),/Importance/);
    assert.throws(()=>mem.search("x".repeat(401)),/Invalid memory search/);
    const row=mem.add({text:"verified fact"});
    assert.throws(()=>mem.update(row.id,{text:""}),/1–2400/);
    assert.equal(mem.find(row.id).version,1);
    assert.throws(()=>mem.remove("../bad-id"),/Invalid memory ID/);
  }finally{mem.close();await rm(dir,{recursive:true,force:true});}
});
