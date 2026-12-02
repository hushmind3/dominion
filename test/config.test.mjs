import test from "node:test";
import assert from "node:assert/strict";
import {readConfig,sessionName,requestText,requestKey} from "../src/config.mjs";

test("Pi bootstrap uses loopback and does not enable actions implicitly",()=>{
  const config=readConfig({DOMINION_DATA:".data",DOMINION_WORKSPACE:"."},"/tmp");
  assert.equal(config.host,"127.0.0.1");
  assert.equal(config.port,4322);
  assert.equal(config.provider,"ollama");
  assert.equal(config.enableActions,false);
  assert.equal(config.dataDir,"/tmp/.data");
});
test("Reject network exposure and arbitrary filenames",()=>{
  assert.throws(()=>readConfig({DOMINION_HOST:"0.0.0.0"}),/loopback/);
  assert.throws(()=>sessionName("../../private"),/Session id/);
  assert.throws(()=>sessionName("test/a"),/Session id/);
  assert.throws(()=>requestKey("a/b"),/requestId/);
  assert.equal(sessionName("owner_01"),"owner_01");
});
test("Bound owner messages and distinguish empty input",()=>{
  assert.equal(requestText(" hello "),"hello");
  assert.throws(()=>requestText("   "),/Message/);
  assert.throws(()=>requestText("x".repeat(64001)),/64000/);
});
