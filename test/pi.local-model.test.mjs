import test from "node:test";
import assert from "node:assert/strict";
import {mkdtemp,readFile,writeFile,rm} from "node:fs/promises";
import {tmpdir} from "node:os";
import {join} from "node:path";
import {validateLocalModel,saveLocalPiModel} from "../src/pi/local-model.mjs";

test("Pi local model registration accepts only loopback compatible endpoints",()=>{
  const valid=validateLocalModel({id:"qwen3:8b",baseUrl:"http://localhost:11434/v1",contextWindow:32768,maxTokens:4096});
  assert.equal(valid.id,"qwen3:8b");
  assert.equal(valid.reasoning,false);
  for(const url of ["https://localhost:11434/v1","http://example.com:11434/v1",
    "http://127.0.0.1:11434/admin","http://user:pass@127.0.0.1:11434/v1",
    "http://127.0.0.1:11434/v1?leak=1"]){
    assert.throws(()=>validateLocalModel({id:"qwen3:8b",baseUrl:url}),/loopback/i,url);
  }
  assert.throws(()=>validateLocalModel({id:"invalid model name",baseUrl:"http://127.0.0.1:11434/v1"}),/model ID/);
  assert.throws(()=>validateLocalModel({id:"qwen3:8b",baseUrl:"http://127.0.0.1:11434/v1",maxTokens:40000,contextWindow:32000}),/smaller/);
});
test("Pi models.json merge preserves existing providers and refreshes official runtime",async()=>{
  const dir=await mkdtemp(join(tmpdir(),"dominion-pi-model-config-"));
  try{
    await writeFile(join(dir,"models.json"),JSON.stringify({providers:{
      preserved:{baseUrl:"https://local.example",api:"openai-completions",models:[{id:"old"}]}
    }}));
    let refreshes=0;
    const pi={
      async refresh(options){assert.equal(options.allowNetwork,false);refreshes++},
      getModel(provider,id){return {provider,id}}
    };
    const result=await saveLocalPiModel({
      id:"qwen3:8b",baseUrl:"http://127.0.0.1:11434/v1",contextWindow:32768,maxTokens:2048
    },pi,{agentDir:dir});
    assert.equal(result.provider,"dominion-local");
    assert.equal(refreshes,1);
    const models=JSON.parse(await readFile(join(dir,"models.json"),"utf8"));
    assert.equal(models.providers.preserved.models[0].id,"old");
    assert.equal(models.providers["dominion-local"].models[0].id,"qwen3:8b");
    assert.equal(models.providers["dominion-local"].apiKey,"local-no-billing");
    await saveLocalPiModel({id:"qwen3:8b",baseUrl:"http://127.0.0.1:11434/v1"},pi,{agentDir:dir});
    const updated=JSON.parse(await readFile(join(dir,"models.json"),"utf8"));
    assert.equal(updated.providers["dominion-local"].models.length,1,"idempotent model replace");
  }finally{await rm(dir,{recursive:true,force:true})}
});
