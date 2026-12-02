import test from "node:test";
import assert from "node:assert/strict";
import {officialPiCli,configurePiCliForSubagents} from "../src/pi/cli-invocation.mjs";

test("official Pi CLI is resolved beside the installed Pi SDK, not the embedding host",()=>{
  const file=officialPiCli("file:///tmp/node_modules/@earendil-works/pi-coding-agent/dist/index.js",()=>true);
  assert.match(file,/pi-coding-agent\/dist\/bundle\/cli\.js$/);
  assert.throws(()=>officialPiCli("file:///tmp/node_modules/@earendil-works/pi-coding-agent/dist/index.js",()=>false),/CLI missing/);
});
test("original host entrypoint is not reused as subagent child command",()=>{
  const args=["node","/project/src/main.mjs"];
  const result=configurePiCliForSubagents({argv:args,cli:"/project/node_modules/pi/dist/bundle/cli.js"});
  assert.equal(result.changed,true);
  assert.match(args[1],/bundle\/cli\.js$/);
  assert.equal(configurePiCliForSubagents({argv:args,cli:args[1]}).changed,false);
});
