import test from "node:test";
import assert from "node:assert/strict";
import {createPiUiBridge} from "../src/pi/ui-bridge.mjs";

test("Pi extension confirmation is delivered and answered only once",async()=>{
  const bridge=createPiUiBridge();
  const seen=[];bridge.subscribe(e=>seen.push(e));
  const promise=bridge.ui.confirm("Project agent","May execute local profile?");
  const [pending]=bridge.snapshot();
  assert.equal(pending.kind,"confirm");
  assert.equal(seen[0].type,"ui_request");
  assert.equal(bridge.resolveRequest(pending.requestId,"yes"),false);
  assert.equal(bridge.resolveRequest(pending.requestId,true),true);
  assert.equal(await promise,true);
  assert.equal(bridge.resolveRequest(pending.requestId,true),false);
  assert.equal(bridge.snapshot().length,0);
  bridge.close();
});
test("Pi Plan Mode select validates options, supports cancellation and broadcasts status",async()=>{
  const bridge=createPiUiBridge();
  const events=[];bridge.subscribe(e=>events.push(e));
  const result=bridge.ui.select("Plan mode",["Execute the plan","Stay in plan mode"]);
  const pending=bridge.snapshot()[0];
  assert.equal(bridge.resolveRequest(pending.requestId,"arbitrary"),false);
  assert.equal(bridge.resolveRequest(pending.requestId,"Execute the plan"),true);
  assert.equal(await result,"Execute the plan");
  const cancel=bridge.ui.select("Plan mode",["Execute"]);
  assert.equal(bridge.resolveRequest(bridge.snapshot()[0].requestId,null),true);
  assert.equal(await cancel,undefined);
  bridge.ui.setStatus("plan-mode","1/3");
  bridge.ui.setWidget("plan-todos",["☐ step 1"]);
  assert.equal(bridge.status()["plan-mode"],"1/3");
  assert.deepEqual(bridge.widgets()["plan-todos"],["☐ step 1"]);
  assert.ok(events.some(e=>e.type==="ui_status"));
  bridge.close();
});
test("Pending Pi extension approvals fail closed when browser session is closed",async()=>{
  const bridge=createPiUiBridge();
  const reply=bridge.ui.confirm("Dangerous action","Confirm?");
  bridge.close();
  assert.equal(await reply,false);
});
