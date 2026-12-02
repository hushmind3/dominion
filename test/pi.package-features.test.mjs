import test from "node:test";
import assert from "node:assert/strict";
import { bundledPiFeatures } from "../src/pi/package-features.mjs";

test("Uses package-owned Pi 1.7.0 examples, never a DOMINION reimplementation",()=>{
  const entry="file:///tmp/node_modules/@earendil-works/pi-coding-agent/dist/index.js";
  const result=bundledPiFeatures(entry,()=>true);
  assert.equal(result.extensions.length,4);
  assert.match(result.extensions[0],/coding-agent\/examples\/extensions\/subagent\/index\.ts$/);
  assert.match(result.extensions[1],/coding-agent\/examples\/extensions\/plan-mode\/index\.ts$/);
  assert.match(result.extensions[2],/coding-agent\/examples\/extensions\/permission-gate\.ts$/);
  assert.match(result.extensions[3],/coding-agent\/examples\/extensions\/protected-paths\.ts$/);
  assert.match(result.promptTemplates[0],/subagent\/prompts$/);
});
test("Fails if packaged original Pi examples are missing",()=>{
  const entry="file:///tmp/node_modules/@earendil-works/pi-coding-agent/dist/index.js";
  assert.throws(()=>bundledPiFeatures(entry,()=>false),/missing its 1.7.0 examples/);
});
