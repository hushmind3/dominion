import test from "node:test";
import assert from "node:assert/strict";
import {mkdtemp,readFile,writeFile,rm} from "node:fs/promises";
import {createHash} from "node:crypto";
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

test("managed release upgrades preserve custom files and preflight before replacing",async()=>{
 const dir=await mkdtemp(join(tmpdir(),"dominion-upgrade-"));
 try{
  await prepareAgentFeatures(dir,{defaultProfile:true});
  const ext=join(dir,"extensions","dominion-memory-v1");
  const index=join(ext,"index.js"),store=join(ext,"store.mjs"),manifest=join(ext,".dominion-managed.json");
  const current=await readFile(index);
  const originalStore=await readFile(store);
  const previous=Buffer.from("// previous managed release\n");
  const old=JSON.parse(await readFile(manifest,"utf8"));
  old.files["index.js"]=createHash("sha1").update("blob "+previous.length+"\0").update(previous).digest("hex");
  await writeFile(index,previous);
  await writeFile(manifest,JSON.stringify(old));
  await writeFile(store,"// user customized");
  await assert.rejects(()=>prepareAgentFeatures(dir,{defaultProfile:true}),/preserve it/);
  assert.deepEqual(await readFile(index),previous,"no managed file changed before preflight completes");
  assert.equal(await readFile(store,"utf8"),"// user customized");
  await writeFile(store,originalStore);
  await prepareAgentFeatures(dir,{defaultProfile:true});
  assert.deepEqual(await readFile(index),current);
  assert.notEqual(JSON.parse(await readFile(manifest,"utf8")).files["index.js"],old.files["index.js"]);
  await prepareAgentFeatures(dir,{defaultProfile:true});
 }finally{await rm(dir,{recursive:true,force:true});}
});
