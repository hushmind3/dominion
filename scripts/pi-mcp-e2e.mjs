/**
 * Real Pi MCP integration against a local stdio MCP JSON-RPC server and a
 * deterministic, local OpenAI-compatible model fixture.
 * Pi's official createMcpExtension owns connection, tool search and dispatch.
 */
import assert from "node:assert/strict";
import {createServer} from "node:http";
import {once} from "node:events";
import {mkdtemp,mkdir,writeFile,readFile,rm} from "node:fs/promises";
import {join} from "node:path";
import {fileURLToPath} from "node:url";
import {tmpdir} from "node:os";
import {ModelRuntime} from "@earendil-works/pi-coding-agent";
import {createPiBridge} from "../src/engine.mjs";

const root=await mkdtemp(join(tmpdir(),"dominion-mcp-e2e-"));
const agentDir=join(root,"agent"),workspace=join(root,"workspace"),sessions=join(root,"sessions");
const originalDir=process.env.PI_CODING_AGENT_DIR;
const pidFile=join(root,"mcp-child.pid");
const originalEntry=process.argv[1];
const mcpScript=fileURLToPath(new URL("./fixtures/mcp-stdio.mjs",import.meta.url));
let pi,model;
let modelRequests=0,mcpToolTurns=0;
function chunk(res,delta,finish=null){
  res.write("data: "+JSON.stringify({
    id:"chatcmpl-mcp-test",object:"chat.completion.chunk",created:1796200000,
    model:"fixture",choices:[{index:0,delta,finish_reason:finish}]
  })+"\n\n");
}
try{
  await Promise.all([mkdir(agentDir,{recursive:true}),mkdir(workspace,{recursive:true})]);
  process.env.PI_CODING_AGENT_DIR=agentDir;
  await writeFile(join(agentDir,"mcp.json"),JSON.stringify({mcpServers:{fixture:{
    command:process.execPath,args:[mcpScript],exposure:"direct",
    env:{DOMINION_MCP_E2E_PID_FILE:pidFile},
    description:"Local Pi MCP tool integration fixture"
  }}}));
  model=createServer(async(req,res)=>{
    if(!req.url?.endsWith("/chat/completions")){res.writeHead(404);res.end();return;}
    let raw="";for await(const data of req)raw+=data;
    const payload=JSON.parse(raw);modelRequests++;
    const previousTool=payload.messages?.find(m=>m.role==="tool");
    res.writeHead(200,{"content-type":"text/event-stream; charset=utf-8"});
    if(previousTool){
      mcpToolTurns++;
      chunk(res,{role:"assistant",content:"MODEL_AFTER_REAL_MCP_TOOL"});chunk(res,{},"stop");
    }else{
      chunk(res,{role:"assistant",tool_calls:[{index:0,id:"tool_mcp_fixture",type:"function",
        function:{name:"mcp__fixture__echo",arguments:JSON.stringify({message:"CHECK_ECHO"})}}]});
      chunk(res,{},"tool_calls");
    }
    res.write("data: [DONE]\n\n");res.end();
  });
  model.listen(0,"127.0.0.1");await once(model,"listening");
  await writeFile(join(agentDir,"models.json"),JSON.stringify({providers:{fixture:{
    api:"openai-completions",baseUrl:"http://127.0.0.1:"+model.address().port+"/v1",
    apiKey:"local-fixture",models:[{id:"fixture",contextWindow:32000,maxTokens:2048,reasoning:false}]
  }}}));
  const runtime=await ModelRuntime.create({
    authPath:join(agentDir,"auth.json"),modelsPath:join(agentDir,"models.json")
  });
  pi=createPiBridge({workspace,sessionDir:sessions,enableActions:true},{createModels:async()=>runtime});
  await pi.selectModel("mcp","fixture","fixture");
  let resources;
  for(let i=0;i<60;i++){
    if(i===0)console.log("MCP_DISCOVERY_WAIT start");
    resources=await pi.resources("mcp");
    if(resources.tools.some(t=>t.name==="mcp__fixture__echo"))break;
    await new Promise(resolve=>setTimeout(resolve,50));
  }
  console.log("MCP_DIAGNOSTICS "+JSON.stringify({tools:resources.tools.map(t=>t.name),errors:resources.diagnostics,extensions:resources.extensions.map(x=>x.path)}));
  assert.ok(resources.tools.some(t=>t.name==="mcp__fixture__echo"),
    "Real Pi MCP tool must be discovered: "+JSON.stringify(resources));
  const response=await pi.send("mcp","Use the MCP echo tool");
  const receipt=response.messages.find(x=>x.role==="tool"&&x.tool==="mcp__fixture__echo");
  assert.ok(receipt,JSON.stringify(response.messages).slice(-2500));
  assert.equal(receipt.error,false,JSON.stringify(receipt));
  assert.match(receipt.text,/MCP_TOOL_EXECUTED:CHECK_ECHO/);
  assert.match(response.answer,/MODEL_AFTER_REAL_MCP_TOOL/);
  assert.ok(modelRequests>=2&&mcpToolTurns>=1);
  console.log("PASS actual Pi MCP stdio discovery / tool dispatch / tool return / model follow-up");
  console.log("REAL_PI_MCP_SUCCESS requests="+modelRequests);
}finally{
  const child=await readFile(pidFile,"utf8").catch(()=>null);
  if(child){try{process.kill(Number(child),"SIGTERM");}catch{/* exited */}}
  if(pi)await Promise.race([pi.close(),new Promise(resolve=>setTimeout(resolve,2000))]);
  if(model){model.close();await once(model,"close").catch(()=>{});}
  process.argv[1]=originalEntry;
  if(originalDir===undefined)delete process.env.PI_CODING_AGENT_DIR;
  else process.env.PI_CODING_AGENT_DIR=originalDir;
  await rm(root,{recursive:true,force:true});
}
