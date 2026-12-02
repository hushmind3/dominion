import test from "node:test";
import assert from "node:assert/strict";
import { createServer } from "node:http";
import { once } from "node:events";
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";

test("Official Pi Durable 1.7.0 executes and reopens a real SQLite transcript",
  {skip:process.env.PI_INTEGRATION_TEST!=="1"},async()=>{
  const {readConfig}=await import("../src/config.mjs");
  const {createPiEngine}=await import("../src/engine.mjs");
  const root=await mkdtemp(join(tmpdir(),"dominion-pi-it-"));
  let providerCalls=0;
  const modelServer=createServer((req,res)=>{
    providerCalls++;
    if(req.url!=="/v1/chat/completions"){res.writeHead(404);res.end();return;}
    res.writeHead(200,{"content-type":"text/event-stream","cache-control":"no-cache"});
    const chunk={id:"fixture-1",object:"chat.completion.chunk",
      created:1770000000,model:"fake-local",
      choices:[{index:0,delta:{role:"assistant",content:"PI_DURABLE_OK"},finish_reason:null}]};
    res.write("data: "+JSON.stringify(chunk)+"\n\n");
    res.write("data: "+JSON.stringify({...chunk,choices:[
      {index:0,delta:{},finish_reason:"stop"}]})+"\n\n");
    res.end("data: [DONE]\n\n");
  });
  modelServer.listen(0,"127.0.0.1");await once(modelServer,"listening");
  const base="http://127.0.0.1:"+modelServer.address().port+"/v1";
  const config=readConfig({DOMINION_DATA:join(root,"db"),
    DOMINION_WORKSPACE:join(root,"workspace"),DOMINION_PROVIDER:"ollama",
    DOMINION_MODEL:"fake-local",DOMINION_BASE_URL:base});
  let pi;
  try{
    pi=createPiEngine(config);
    const first=await pi.send("general","Return exactly PI_DURABLE_OK","turn_one",[
      {kind:"fileExists",path:"report.txt"}
    ]);
    assert.equal(first.status,"verification_failed",JSON.stringify(first));
    assert.equal(first.verified,false,"Model text alone cannot prove file creation");
    assert.match(first.answer,/PI_DURABLE_OK/);
    await writeFile(join(config.workspace,"report.txt"),"ACTUAL_ARTIFACT_PRESENT");
    const second=await pi.send("general","Return exactly PI_DURABLE_OK","turn_two",[
      {kind:"fileContains",path:"report.txt",contains:"ACTUAL_ARTIFACT_PRESENT"}
    ]);
    assert.equal(second.status,"completed",JSON.stringify(second));
    assert.equal(second.verified,true,"Existing correct file is independent completion evidence");
    const history=await pi.transcript("general");
    assert.ok(history.items.length>=2,JSON.stringify(history));
    await pi.close();pi=null;
    const previousCalls=providerCalls;
    pi=createPiEngine(config);
    const resumed=await pi.transcript("general");
    assert.ok(resumed.items.length>=2);
    const replayed=await pi.send("general","Return exactly PI_DURABLE_OK","turn_two",[
      {kind:"fileContains",path:"report.txt",contains:"ACTUAL_ARTIFACT_PRESENT"}
    ]);
    assert.equal(replayed.verified,true,JSON.stringify(replayed));
    assert.equal(providerCalls,previousCalls,
      "Reopening Pi Durable and resubmitting the same requestId must not rebill a model request");
  }finally{
    await pi?.close();
    modelServer.close();await once(modelServer,"close");
    await rm(root,{recursive:true,force:true});
  }
});
