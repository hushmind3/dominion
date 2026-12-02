/**
 * Repro for upstream Pi embedded-SDK subagent CLI invocation issue #9872.
 * Exercises the UNMODIFIED official extension, its real child Pi CLI process,
 * its model request and tool result in the outer official AgentSession.
 * All model responses are served locally; no external credentials or cost.
 */
import assert from "node:assert/strict";
import {createServer} from "node:http";
import {once} from "node:events";
import {mkdtemp,mkdir,readFile,writeFile,rm} from "node:fs/promises";
import {join} from "node:path";
import {tmpdir} from "node:os";
import {ModelRuntime} from "@earendil-works/pi-coding-agent";
import {createPiBridge} from "../src/engine.mjs";
import {officialPiCli} from "../src/pi/cli-invocation.mjs";

const root=await mkdtemp(join(tmpdir(),"dominion-pi-subagent-"));
const agentDir=join(root,"agent"),workspace=join(root,"workspace"),sessions=join(root,"sessions");
const originalEnv=process.env.PI_CODING_AGENT_DIR;
const originalEntry=process.argv[1];
let server,bridge;
let childRequests=0,parentRequests=0,parallelChildRequests=0,chainChildRequests=0;
const childText="CHILD_AGENT_COMPLETED_REAL_PI_CLI";
const parentText="PARENT_READ_REAL_CHILD_RESULT";
function chunk(res,delta,reason=null){
  res.write("data: "+JSON.stringify({
    id:"chatcmpl-subagent",object:"chat.completion.chunk",created:1796200000,
    model:"fixture",choices:[{index:0,delta,finish_reason:reason}]
  })+"\n\n");
}
try{
  await mkdir(join(agentDir,"agents"),{recursive:true});
  await mkdir(workspace,{recursive:true});
  await writeFile(join(agentDir,"agents","smoke.md"),[
    "---","name: smoke","description: Stock Pi child process integration test",
    "tools: read, ls","---","You are the Pi SDK child process. Respond to the test task.",""
  ].join("\n"));
  process.env.PI_CODING_AGENT_DIR=agentDir;
  server=createServer(async(req,res)=>{
    if(!req.url?.endsWith("/chat/completions")){res.writeHead(404);res.end();return;}
    let raw="";
    for await(const data of req)raw+=data.toString();
    const request=JSON.parse(raw);
    const messages=JSON.stringify(request.messages??[]);
    res.writeHead(200,{"content-type":"text/event-stream; charset=utf-8"});
    if(request.messages?.some(m=>m.role==="tool")){
      chunk(res,{role:"assistant",content:parentText});chunk(res,{},"stop");
    }else if(messages.includes("Task: Parallel alpha task")){
      parallelChildRequests++;
      chunk(res,{role:"assistant",content:"PARALLEL_ALPHA_OK"});chunk(res,{},"stop");
    }else if(messages.includes("Task: Parallel beta task")){
      parallelChildRequests++;
      chunk(res,{role:"assistant",content:"PARALLEL_BETA_OK"});chunk(res,{},"stop");
    }else if(messages.includes("Task: Chain first task")){
      chainChildRequests++;
      chunk(res,{role:"assistant",content:"CHAIN_FIRST_OK"});chunk(res,{},"stop");
    }else if(messages.includes("Task: Chain second task")){
      chainChildRequests++;
      const previous=messages.includes("CHAIN_FIRST_OK");
      chunk(res,{role:"assistant",content:previous?"CHAIN_SECOND_HAS_PREVIOUS_OK":"CHAIN_PREVIOUS_MISSING"});
      chunk(res,{},"stop");
    }else if(messages.includes("Task: Child smoke instruction")){
      childRequests++;
      chunk(res,{role:"assistant",content:childText});chunk(res,{},"stop");
    }else if(messages.includes("Delegate the parallel agents")){
      parentRequests++;
      chunk(res,{role:"assistant",tool_calls:[{
        index:0,id:"tool_parallel_fixture",type:"function",
        function:{name:"subagent",arguments:JSON.stringify({
          tasks:[{agent:"smoke",task:"Parallel alpha task"},{agent:"smoke",task:"Parallel beta task"}],
          agentScope:"user"
        })}
      }]});
      chunk(res,{},"tool_calls");
    }else if(messages.includes("Delegate the chain agents")){
      parentRequests++;
      chunk(res,{role:"assistant",tool_calls:[{
        index:0,id:"tool_chain_fixture",type:"function",
        function:{name:"subagent",arguments:JSON.stringify({
          chain:[{agent:"smoke",task:"Chain first task"},{agent:"smoke",task:"Chain second task using {previous}"}],
          agentScope:"user"
        })}
      }]});
      chunk(res,{},"tool_calls");
    }else if(messages.includes("Delegate the smoke agent")){
      parentRequests++;
      chunk(res,{role:"assistant",tool_calls:[{
        index:0,id:"tool_subagent_fixture",type:"function",
        function:{name:"subagent",arguments:JSON.stringify({
          agent:"smoke",task:"Child smoke instruction",agentScope:"user"
        })}
      }]});
      chunk(res,{},"tool_calls");
    }else {
      chunk(res,{role:"assistant",content:"UNEXPECTED_INPUT "+messages.slice(0,160)});
      chunk(res,{},"stop");
    }
    res.write("data: [DONE]\n\n");res.end();
  });
  server.listen(0,"127.0.0.1");await once(server,"listening");
  await writeFile(join(agentDir,"models.json"),JSON.stringify({providers:{fixture:{
    baseUrl:"http://127.0.0.1:"+server.address().port+"/v1",
    api:"openai-completions",apiKey:"local-fixture",models:[{
      id:"fixture",contextWindow:32000,maxTokens:2048,reasoning:false
    }]
  }}}));
  const runtime=await ModelRuntime.create({
    modelsPath:join(agentDir,"models.json"),authPath:join(agentDir,"auth.json")
  });
  bridge=createPiBridge({workspace,sessionDir:sessions,enableActions:true},
    {createModels:async()=>runtime});
  await bridge.selectModel("parent","fixture","fixture");
  assert.equal(process.argv[1],officialPiCli(),"official Pi CLI must be the child launch target");
  const capabilities=await bridge.resources("parent");
  assert.ok(capabilities.tools.some(t=>t.name==="subagent"),"official Pi subagent loaded");
  const result=await bridge.send("parent","Delegate the smoke agent");
  const childResult=result.messages.find(m=>m.role==="tool"&&m.tool==="subagent");
  assert.ok(childResult,JSON.stringify(result.messages).slice(-2200));
  assert.equal(childResult.error,false,JSON.stringify(childResult));
  assert.match(childResult.text,/CHILD_AGENT_COMPLETED_REAL_PI_CLI/);
  assert.ok(childRequests>=1,"real child CLI must reach the model fixture");
  assert.ok(parentRequests>=1,"real outer Pi model requested subagent tool");
  assert.match(result.answer,/PARENT_READ_REAL_CHILD_RESULT/);
  console.log("PASS real Pi example subagent spawned stock CLI child; model requests="+childRequests);
  console.log("PASS parent received child tool evidence and continued model turn");
  await bridge.selectModel("parallel","fixture","fixture");
  const parallel=await bridge.send("parallel","Delegate the parallel agents");
  const parallelResult=parallel.messages.find(m=>m.role==="tool"&&m.tool==="subagent");
  assert.ok(parallelResult,JSON.stringify(parallel.messages).slice(-1200));
  assert.equal(parallelResult.error,false,JSON.stringify(parallelResult));
  assert.match(parallelResult.text,/PARALLEL_ALPHA_OK/);
  assert.match(parallelResult.text,/PARALLEL_BETA_OK/);
  assert.ok(parallelChildRequests>=2);
  assert.match(parallel.answer,/PARENT_READ_REAL_CHILD_RESULT/);
  console.log("PASS original Pi parallel subagents spawned both real CLI children");
  await bridge.selectModel("chain","fixture","fixture");
  const chained=await bridge.send("chain","Delegate the chain agents");
  const chainResult=chained.messages.find(m=>m.role==="tool"&&m.tool==="subagent");
  assert.ok(chainResult,JSON.stringify(chained.messages).slice(-1200));
  assert.equal(chainResult.error,false,JSON.stringify(chainResult));
  // Official Pi chain tool returns the final stage text; intermediate stage is carried via {previous}.
  assert.ok(chainChildRequests>=2,"both original Pi CLI chain stages must actually execute");
  assert.match(chainResult.text,/CHAIN_SECOND_HAS_PREVIOUS_OK/);
  assert.match(chained.answer,/PARENT_READ_REAL_CHILD_RESULT/);
  console.log("PASS original Pi sequential subagent chain passes {previous} between CLI children");
  console.log("REAL_PI_SUBAGENT_SUCCESS");
}finally{
  if(bridge)await bridge.close();
  if(server){server.close();await once(server,"close").catch(()=>{});}
  process.argv[1]=originalEntry;
  if(originalEnv===undefined)delete process.env.PI_CODING_AGENT_DIR;
  else process.env.PI_CODING_AGENT_DIR=originalEnv;
  await rm(root,{recursive:true,force:true});
}
