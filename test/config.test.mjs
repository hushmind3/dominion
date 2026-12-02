import test from "node:test";
import assert from "node:assert/strict";
import {readConfig,sessionName,requestText} from "../src/config.mjs";
test("Pi backend is localhost-only, read-only by default",()=>{
  const c=readConfig({},"/tmp/dominion");
  assert.equal(c.host,"127.0.0.1");assert.equal(c.port,4322);
  assert.equal(c.enableActions,false);
  assert.equal(c.sessionDir,"/tmp/dominion/.data/pi-sessions");
});
test("session path traversal and malformed messages rejected",()=>{
  assert.throws(()=>readConfig({DOMINION_HOST:"0.0.0.0"}),/loopback/);
  assert.throws(()=>sessionName("../private"),/Invalid session/);
  assert.throws(()=>sessionName("a/b"),/Invalid session/);
  assert.equal(sessionName("safe_123"),"safe_123");
  assert.equal(requestText(" hello "),"hello");
  assert.throws(()=>requestText("  "),/Message/);
});
