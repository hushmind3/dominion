/**
 * Deterministic real Pi model/tool E2E against a local OpenAI-compatible test
 * server. No network API key or model charges. Exercises stock Pi chat
 * streaming, native tool calls, file receipts and JSONL resume.
 */
import assert from "node:assert/strict";
import {createServer} from "node:http";
import {once} from "node:events";
import {mkdtemp,mkdir,readFile,writeFile,rm} from "node:fs/promises";
import {join} from "node:path";
import {tmpdir} from "node:os";
import {ModelRuntime} from "@earendil-works/pi-coding-agent";
import {createPiBridge} from "../src/engine.mjs";
import {parseOfficialPiHtml} from "./fixtures/read-pi-export.mjs";
import {makeHttpServer} from "../src/http.mjs";

const root=await mkdtemp(join(tmpdir(),"dominion-pi-e2e-"));
const agentDir=join(root,"agent");
const workspace=join(root,"workspace");
const sessions=join(root,"sessions");
await Promise.all([mkdir(agentDir,{recursive:true}),mkdir(workspace,{recursive:true})]);
const savedDir=process.env.PI_CODING_AGENT_DIR;
process.env.PI_CODING_AGENT_DIR=agentDir;
const expected="Pi actually wrote this file";
let requests=0,toolResponses=0;
function sendStream(response,delta,finish=null){
  response.write("data: "+JSON.stringify({
    id:"chatcmpl-dominion-test",object:"chat.completion.chunk",
    created:1796200000,model:"fixture",choices:[{index:0,delta,finish_reason:finish}]
  })+"\n\n");
}
const provider=createServer(async(req,res)=>{
  if(!req.url?.endsWith("/chat/completions")){
    res.writeHead(404);res.end();return;
  }
  let body="";
  for await(const chunk of req)body+=chunk;
  const payload=JSON.parse(body);
  requests++;
  res.writeHead(200,{"content-type":"text/event-stream; charset=utf-8","cache-control":"no-cache","connection":"close"});
  const existingTool=payload.messages?.some(message=>message.role==="tool");
  const transcript=JSON.stringify(payload.messages??[]);
  if(transcript.includes("Recall my DOMINION preference")){
    const reply=transcript.includes("UPDATED-ORBIT")?"MEMORY_UPDATED_FACT_SEEN":
      transcript.includes("CITRUS-LOOP")?"MEMORY_ORIGINAL_FACT_SEEN":"MEMORY_FACT_ABSENT";
    sendStream(res,{role:"assistant",content:reply});
    sendStream(res,{},"stop");
    res.write("data: [DONE]\n\n");res.end();
    return;
  }
  if(!existingTool&&JSON.stringify(payload.messages??[]).includes("Make a plan for this task")){
    sendStream(res,{role:"assistant",content:"Plan:\n1. Read source\n2. Summarize findings"});
    sendStream(res,{},"stop");
  }else if(existingTool){
    toolResponses++;
    sendStream(res,{role:"assistant",content:"DONE: artifact persisted"});sendStream(res,{},"stop");
  }else if(JSON.stringify(payload.messages??[]).includes("Create the fixture")){
    sendStream(res,{role:"assistant",tool_calls:[{index:0,id:"call_fixture",type:"function",
      function:{name:"write",arguments:JSON.stringify({path:join(workspace,"artifact.txt"),content:expected})}}]});
    sendStream(res,{},"tool_calls");
  }else{
    sendStream(res,{role:"assistant",content:"Hello from actual Pi model streaming"});
    sendStream(res,{},"stop");
  }
  res.write("data: [DONE]\n\n");res.end();
});
let bridge,uiServer;
try{
  provider.listen(0,"127.0.0.1");await once(provider,"listening");
  const base="http://127.0.0.1:"+provider.address().port+"/v1";
  const modelsPath=join(agentDir,"models.json");
  await writeFile(modelsPath,JSON.stringify({providers:{fixture:{
    baseUrl:base,api:"openai-completions",apiKey:"fixture-local-only",
    models:[{id:"fixture",name:"Local E2E Fixture",contextWindow:32000,maxTokens:2048,reasoning:false}]
  }}}));
  const runtime=await ModelRuntime.create({modelsPath,authPath:join(agentDir,"auth.json")});
  assert.ok(runtime.getModel("fixture","fixture"),"Pi custom provider registered");
  const cfg={workspace,sessionDir:sessions,enableActions:true};
  const options={createModels:async()=>runtime};
  bridge=createPiBridge(cfg,options);
  const model=await bridge.selectModel("e2e","fixture","fixture");
  assert.equal(model.model,"fixture");
  const hello=await bridge.send("e2e","Say hello");
  assert.equal(hello.status,"completed");
  assert.match(hello.answer,/Hello from actual Pi/);
  console.log("PASS real Pi native inference and stream: "+hello.answer);
  const result=await bridge.send("e2e","Create the fixture file.");
  assert.equal(result.status,"completed");
  assert.match(result.answer,/DONE: artifact persisted/);
  assert.equal(await readFile(join(workspace,"artifact.txt"),"utf8"),expected);
  assert.ok(toolResponses>0,"the Pi tool call produced a second model turn");
  console.log("PASS real Pi tool execution, verified persisted file, second model turn");
  // Exercise Plan Mode's real ctx.ui.select() using the browser transport.
  await bridge.selectModel("planning","fixture","fixture");
  const planMode=await bridge.send("planning","/plan");
  assert.equal(planMode.status,"command_handled");
  const waiting=bridge.send("planning","Make a plan for this task");
  let request;
  for(let i=0;i<120;i++){
    const state=await bridge.pendingUi("planning");
    request=state.requests.find(entry=>entry.kind==="select"&&entry.title.includes("Plan"));
    if(request)break;
    await new Promise(resolve=>setTimeout(resolve,25));
  }
  assert.ok(request,"Stock Pi Plan Mode requested a real browser selection");
  assert.ok(request.options.includes("Stay in plan mode"));
  await bridge.answerUi("planning",request.requestId,"Stay in plan mode");
  const planned=await waiting;
  assert.equal(planned.status,"completed");
  console.log("PASS real Pi Plan Mode selection through browser UI request/answer transport");
  // Real Pi + HTTP + independent acceptance: a "done" text is not a pass.
  await bridge.selectModel("acceptance","fixture","fixture");
  uiServer=makeHttpServer(bridge,cfg);
  uiServer.listen(0,"127.0.0.1");await once(uiServer,"listening");
  const endpoint="http://127.0.0.1:"+uiServer.address().port+"/api/sessions/acceptance/messages";
  const accepted=await fetch(endpoint,{method:"POST",headers:{"content-type":"application/json"},
    body:JSON.stringify({text:"Create the fixture file.",checks:[{
      kind:"fileContains",path:"artifact.txt",contains:expected
    }]})});
  const evidence=await accepted.json();
  assert.equal(accepted.status,200,JSON.stringify(evidence));
  assert.equal(evidence.verification.passed,true);
  console.log("PASS real Pi + HTTP independent artifact acceptance (200)");
  const rejected=await fetch(endpoint,{method:"POST",headers:{"content-type":"application/json"},
    body:JSON.stringify({text:"Say hello",checks:[{
      kind:"fileContains",path:"artifact.txt",contains:"wrong acceptance"
    }]})});
  const failing=await rejected.json();
  assert.equal(rejected.status,422,JSON.stringify(failing));
  assert.equal(failing.verification.passed,false);
  console.log("PASS false Pi completion rejected by independent artifact check (422)");
  // An owner-controlled fact travels across independent Pi JSONL sessions
  // via Pi's own before_agent_start structured prompt section.
  const baseHttp="http://127.0.0.1:"+uiServer.address().port;
  const makeRequest=async(path,method,payload)=>{
    const response=await fetch(baseHttp+path,{method,...(payload===undefined?{}:{
      headers:{"content-type":"application/json"},body:JSON.stringify(payload)
    })});
    const data=await response.json();
    assert.ok(response.ok,JSON.stringify(data));return data;
  };
  const fact=await makeRequest("/api/memory","POST",{
    text:"DOMINION preference keyword CITRUS-LOOP",importance:3,sourceSession:"e2e"
  });
  assert.equal(fact.version,1);
  assert.ok((await makeRequest("/api/memory?q=DOMINION","GET")).facts.some(item=>item.id===fact.id));
  await bridge.selectModel("memoryA","fixture","fixture");
  const originalFact=await bridge.send("memoryA","Recall my DOMINION preference");
  assert.equal(originalFact.answer,"MEMORY_ORIGINAL_FACT_SEEN");
  const updated=await makeRequest("/api/memory/"+fact.id,"PATCH",{
    text:"DOMINION preference keyword UPDATED-ORBIT",importance:3
  });
  assert.equal(updated.version,2);
  const memoryHistory=await makeRequest("/api/memory/"+fact.id+"/revisions","GET");
  assert.equal(memoryHistory.revisions[0].text,fact.text);
  await bridge.selectModel("memoryB","fixture","fixture");
  const changedFact=await bridge.send("memoryB","Recall my DOMINION preference");
  assert.equal(changedFact.answer,"MEMORY_UPDATED_FACT_SEEN");
  await makeRequest("/api/memory/"+fact.id,"DELETE");
  const afterRemove=await makeRequest("/api/memory?q=DOMINION","GET");
  assert.ok(!afterRemove.facts.some(item=>item.id===fact.id));
  await bridge.selectModel("memoryC","fixture","fixture");
  const forgotten=await bridge.send("memoryC","Recall my DOMINION preference");
  assert.equal(forgotten.answer,"MEMORY_FACT_ABSENT");
  console.log("PASS Pi confirmed long-term memory retrieved, corrected and deleted across isolated JSONL sessions");
  uiServer.close();await once(uiServer,"close");uiServer=null;
  await bridge.close();bridge=null;
  const resumed=createPiBridge(cfg,options);bridge=resumed;
  const history=await resumed.transcript("e2e");
  assert.ok(memoryHistory.messages.some(item=>item.role==="tool"&&item.tool==="write"));
  assert.ok(memoryHistory.messages.some(item=>item.role==="assistant"&&item.text.includes("DONE")));
  console.log("PASS official Pi JSONL session reopen with persisted tool receipts");
  const exported=await resumed.exportHtml("e2e");
  assert.equal(exported.name,"dominion-e2e.html");
  assert.ok(exported.content.length>1000);
  const nativeSession=parseOfficialPiHtml(exported.content.toString("utf8"));
  assert.match(JSON.stringify(nativeSession.entries),/DONE: artifact persisted/);
  console.log("PASS official Pi AgentSession.exportToHtml with real persisted session evidence");
  const localSettings=await resumed.configureLocalModel({
    id:"fixture-local",baseUrl:base,contextWindow:32000,maxTokens:2048
  });
  assert.equal(localSettings.provider,"dominion-local");
  assert.ok(runtime.getModel("dominion-local","fixture-local"),
    "Real Pi ModelRuntime must register the new local endpoint");
  const savedModels=JSON.parse(await readFile(modelsPath,"utf8"));
  assert.ok(savedModels.providers.fixture,"Existing Pi provider must be retained");
  await resumed.selectModel("local","dominion-local","fixture-local");
  const localReply=await resumed.send("local","Say hello");
  assert.match(localReply.answer,/Hello from actual Pi/);
  console.log("PASS stock Pi models.json local Ollama-style endpoint registration + native model request");
  console.log("REAL_PI_E2E_SUCCESS requests="+requests+" toolReplies="+toolResponses);
}finally{
  if(uiServer){uiServer.close();await once(uiServer,"close").catch(()=>{});}
  if(bridge)await bridge.close();
  provider.close();await once(provider,"close").catch(()=>{});
  if(savedDir===undefined)delete process.env.PI_CODING_AGENT_DIR;
  else process.env.PI_CODING_AGENT_DIR=savedDir;
  await rm(root,{recursive:true,force:true});
}
