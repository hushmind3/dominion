/**
 * Real Pi AgentSession steer/followUp queue E2E. Calls public Node API
 * while a model request is active, proves native Pi (not a custom task
 * scheduler) delivers the new user input on a subsequent model request.
 */
import assert from "node:assert/strict";
import {createServer} from "node:http";
import {once} from "node:events";
import {mkdtemp,mkdir,writeFile,rm} from "node:fs/promises";
import {join} from "node:path";
import {tmpdir} from "node:os";
import {ModelRuntime} from "@earendil-works/pi-coding-agent";
import {createPiBridge} from "../src/engine.mjs";
import {makeHttpServer} from "../src/http.mjs";

const root=await mkdtemp(join(tmpdir(),"dominion-pi-queue-"));
const agentDir=join(root,"agent"),workspace=join(root,"workspace"),sessionDir=join(root,"sessions");
const originalDir=process.env.PI_CODING_AGENT_DIR,originalArgv=process.argv[1];
const delay=ms=>new Promise(resolve=>setTimeout(resolve,ms));
let model,http,bridge,requests=0,queuedRequests=0;
function writeChunk(res,delta,finish=null){
  res.write("data: "+JSON.stringify({id:"chatcmpl-queue-test",object:"chat.completion.chunk",
    created:1796200000,model:"fixture",choices:[{index:0,delta,finish_reason:finish}]})+"\n\n");
}
async function request(base,path,method="GET",payload){
  const response=await fetch(base+path,{method,...(payload===undefined?{}:{
    headers:{"content-type":"application/json"},body:JSON.stringify(payload)
  })});
  const body=await response.json();
  if(!response.ok)throw Error("HTTP "+response.status+" "+JSON.stringify(body));
  return body;
}
async function until(predicate,label){
  for(let n=0;n<200;n++){
    if(predicate())return;
    await delay(20);
  }
  throw Error("Timed out waiting for "+label);
}
try{
  await Promise.all([mkdir(agentDir,{recursive:true}),mkdir(workspace,{recursive:true})]);
  process.env.PI_CODING_AGENT_DIR=agentDir;
  model=createServer(async(req,res)=>{
    if(!req.url?.endsWith("/chat/completions")){res.writeHead(404);res.end();return;}
    let body="";for await(const data of req)body+=data;
    requests++;
    const messages=JSON.stringify(JSON.parse(body).messages??[]);
    // First call remains pending long enough for the live steering/followUp API.
    const isQueued=messages.includes("NATIVE_FOLLOWUP")||messages.includes("NATIVE_STEER");
    if(!isQueued)await delay(400);
    else queuedRequests++;
    res.writeHead(200,{"content-type":"text/event-stream; charset=utf-8"});
    writeChunk(res,{role:"assistant",content:isQueued?"QUEUED_PI_INSTRUCTION_COMPLETED":"ORIGINAL_PI_TURN_COMPLETED"});
    writeChunk(res,{},"stop");res.write("data: [DONE]\n\n");res.end();
  });
  model.listen(0,"127.0.0.1");await once(model,"listening");
  await writeFile(join(agentDir,"models.json"),JSON.stringify({providers:{fixture:{
    baseUrl:"http://127.0.0.1:"+model.address().port+"/v1",api:"openai-completions",
    apiKey:"local-fixture",models:[{id:"fixture",contextWindow:32000,maxTokens:2048,reasoning:false}]
  }}}));
  const runtime=await ModelRuntime.create({
    modelsPath:join(agentDir,"models.json"),authPath:join(agentDir,"auth.json")
  });
  bridge=createPiBridge({workspace,sessionDir,enableActions:false},{createModels:async()=>runtime});
  http=makeHttpServer(bridge,{workspace});
  http.listen(0,"127.0.0.1");await once(http,"listening");
  const base="http://127.0.0.1:"+http.address().port;
  for(const [mode,text] of [["followUp","NATIVE_FOLLOWUP"],["steer","NATIVE_STEER"]]){
    const id="queue_"+mode,previous=requests;
    await bridge.selectModel(id,"fixture","fixture");
    const ongoing=request(base,"/api/sessions/"+id+"/messages","POST",{text:"Start a deliberately slow Pi turn"});
    await until(()=>requests>previous,"Pi model start "+mode);
    const queued=await request(base,"/api/sessions/"+id+"/queue","POST",{text,mode});
    assert.equal(queued.disposition,"queued");
    assert.ok(queued.count>=1,JSON.stringify(queued));
    const observed=await request(base,"/api/sessions/"+id+"/queue");
    assert.ok(observed.count>=1,"Pi native queue must be visible while running");
    const response=await ongoing;
    assert.equal(response.status,"completed");
    const transcript=await request(base,"/api/sessions/"+id+"/messages");
    assert.ok(transcript.messages.some(m=>m.role==="assistant"&&m.text.includes("QUEUED_PI_INSTRUCTION_COMPLETED")),
      JSON.stringify(transcript.messages).slice(-1500));
    const empty=await request(base,"/api/sessions/"+id+"/queue");
    assert.equal(empty.count,0,"Pi must drain queue by itself");
    console.log("PASS real stock Pi "+mode+" message queued during active model call and executed");
  }
  assert.ok(queuedRequests>=2,"real Pi model requests must include both delivered queued inputs");
  console.log("REAL_PI_NATIVE_QUEUE_SUCCESS requests="+requests+" queued="+queuedRequests);
}finally{
  if(http){http.close();await once(http,"close").catch(()=>{});}
  if(bridge)await bridge.close();
  if(model){model.close();await once(model,"close").catch(()=>{});}
  process.argv[1]=originalArgv;
  if(originalDir===undefined)delete process.env.PI_CODING_AGENT_DIR;
  else process.env.PI_CODING_AGENT_DIR=originalDir;
  await rm(root,{recursive:true,force:true});
}
