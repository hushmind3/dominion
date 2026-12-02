/**
 * Real, offline SDK smoke: imports the installed Pi 1.7.0 package, starts a
 * real AgentSession, loads real extensions/Skills, tests the HTTP transport,
 * and exercises compiled React static assets. No model API key or paid calls.
 */
import {mkdtemp,rm,readFile} from "node:fs/promises";
import {tmpdir} from "node:os";
import {join,resolve} from "node:path";
import {once} from "node:events";
import assert from "node:assert/strict";
import {createPiBridge} from "../src/engine.mjs";
import {makeHttpServer} from "../src/http.mjs";

const data=await mkdtemp(join(tmpdir(),"dominion-pi-real-"));
const actions=process.argv.includes("--actions");
const config={host:"127.0.0.1",port:4322,workspace:resolve("."),
  sessionDir:data,enableActions:actions};
const bridge=createPiBridge(config);
let server;
let passed=0;
function ok(description,condition){
  assert.ok(condition,description);
  passed++;
  console.log("PASS "+description);
}
async function json(base,path){
  const response=await fetch(base+path);
  const text=await response.text();
  assert.equal(response.status,200,path+" "+text);
  return JSON.parse(text);
}
try{
  const history=await bridge.transcript("smoke");
  ok("official Pi AgentSession boots and owns session transcript",
    history.session==="smoke"&&Array.isArray(history.messages));
  const configState=await bridge.currentModel("smoke");
  ok("Pi supplies real active tool names",Array.isArray(configState.tools)&&configState.tools.includes("read"));
  const resources=await bridge.resources("smoke");
  ok("Pi ResourceLoader enumerates real tools",resources.tools.some(t=>t.name==="read"));
  ok("Pi ResourceLoader exposes extensions/Skills/context",Array.isArray(resources.extensions)&&
    Array.isArray(resources.skills)&&Array.isArray(resources.contextFiles));
  if(actions){
    const names=resources.tools.map(tool=>tool.name);
    ok("stock Pi official subagent extension discovered",names.includes("subagent"));
    ok("stock Pi plan mode extension loaded",resources.extensions.some(ext=>String(ext.path).includes("plan-mode")));
    const planCommand=await bridge.send("smoke","/plan");
    ok("real official Pi /plan extension command runs without a model call",
      planCommand.status==="command_handled");
    const ui=await bridge.pendingUi("smoke");
    ok("real Pi Plan Mode publishes status to browser UI bridge",
      Object.keys(ui.statuses).includes("plan-mode"));
  }else{
    ok("read-only session does not expose stock child-process subagent",
      !resources.tools.some(t=>t.name==="subagent"));
  }
  const tree=await bridge.tree("smoke");
  ok("Pi native session tree accessible",Array.isArray(tree.nodes));
  server=makeHttpServer(bridge);
  server.listen(0,"127.0.0.1");await once(server,"listening");
  const base="http://127.0.0.1:"+server.address().port;
  const health=await json(base,"/api/health");
  ok("HTTP server routes real Pi instance",health.runtime==="pi-coding-agent");
  const raw=await json(base,"/api/sessions/smoke/messages");
  ok("HTTP session transcript belongs to Pi",raw.session==="smoke");
  const inventory=await json(base,"/api/sessions/smoke/resources");
  ok("HTTP resource catalog reflects installed Pi",inventory.tools.length===resources.tools.length);
  const treeHttp=await json(base,"/api/sessions/smoke/tree");
  ok("HTTP native tree route",Array.isArray(treeHttp.nodes));
  if(!actions){
    const home=await fetch(base+"/");
    const html=await home.text();
    ok("compiled React HTML served by Node",home.status===200&&html.includes("id=\"root\""));
  }
  const ended=await fetch(base+"/api/sessions/smoke/abort",{method:"POST"});
  ok("HTTP native abort returns",ended.status===200);
  console.log("REAL_PI_SDK_SMOKE_SUCCESS "+passed+" checks actions="+actions);
}finally{
  if(server){server.close();await once(server,"close");}
  await bridge.close();
  await rm(data,{recursive:true,force:true});
}
