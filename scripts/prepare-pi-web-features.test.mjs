import test from "node:test";
import assert from "node:assert/strict";
import {mkdtemp,readFile,writeFile,rm} from "node:fs/promises";
import {tmpdir} from "node:os";
import {join} from "node:path";
import {prepareAgentFeatures} from "./prepare-pi-web-features.mjs";
import {launchConfig} from "./start-pi-web.mjs";
test("installs actual memory extension and pinned native MCP configuration",async()=>{
 const dir=await mkdtemp(join(tmpdir(),"dominion-features-"));
 try{
  await prepareAgentFeatures(dir,{defaultProfile:true});
  const ext=join(dir,"extensions","dominion-memory-v1","index.js");
  assert.match(await readFile(ext,"utf8"),/dominion_memory_remember/);
  const file=join(dir,"mcp.json");
  const config=JSON.parse(await readFile(file,"utf8"));
  assert.equal(config.mcpServers.dominion_browser.args[1],"@playwright/mcp@0.0.79");
  await writeFile(file,'{"mcpServers":{}}');
  await prepareAgentFeatures(dir,{defaultProfile:true});
  assert.equal(await readFile(file,"utf8"),'{"mcpServers":{}}');
  await writeFile(ext,"// customized");
  await assert.rejects(()=>prepareAgentFeatures(dir,{defaultProfile:true}),/preserve it/);
 }finally{await rm(dir,{recursive:true,force:true});}
});
test("external profile isolates memory and does not seed external MCP",async()=>{
 const dir=await mkdtemp(join(tmpdir(),"dominion-external-"));
 try{
  assert.equal(launchConfig({PI_CODING_AGENT_DIR:dir}).env.DOMINION_MEMORY_DB,join(dir,"memory.sqlite"));
  await prepareAgentFeatures(dir);
  await assert.rejects(readFile(join(dir,"mcp.json")),e=>e.code==="ENOENT");
 }finally{await rm(dir,{recursive:true,force:true});}
});
