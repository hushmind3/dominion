// Real Pi Durable against a deterministic local HTTP provider; no paid API.
import test from "node:test";
import assert from "node:assert/strict";
import { mkdtemp, mkdir, rm, writeFile, stat, readFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";

const runner=fileURLToPath(new URL("./runner.mjs",import.meta.url));
const limits={maxModelCalls:4,maxSteps:4,maxToolCalls:4,maxEstimatedTokens:100000,maxElapsedMs:15000};
async function execute(config,hostTool,{interrupt=false,history=[]}={}){
  const child=spawn(process.execPath,[runner],{stdio:["pipe","pipe","pipe"],env:{...process.env,DOMINION_PI_API_KEY:"fixture"}});
  const errors=[],events=[];
  child.stderr.on("data",b=>errors.push(b.toString()));
  const lines=createInterface({input:child.stdout});
  const exited=new Promise((resolve,reject)=>{child.once("error",reject);child.once("close",resolve)});
  const timeout=setTimeout(()=>child.kill(),20000);
  const send=value=>child.stdin.write(JSON.stringify(value)+"\n");
  try{
    send({type:"start",...config});
    for await(const line of lines){
      const event=JSON.parse(line);events.push(event);
      if(event.type==="model_admission")send({type:"model_admission_result",id:event.id,ok:true});
      if(event.type==="history_import")send({type:"history_result",id:event.id,ok:true,messages:history});
      if(event.type==="native_tool_begin"){
        send({type:"native_tool_permit",id:event.id,ok:true,result:{nativePermit:true,
          path:join(config.cwd,event.arguments.path??"a.txt"),cwd:config.cwd}});
      }
      if(event.type==="native_tool_end")send({type:"native_tool_settled",id:event.id,ok:true});
      if(event.type==="tool_call"){
        const result=await hostTool(event);
        if(interrupt){child.kill("SIGKILL");continue;}
        send({type:"tool_result",id:event.id,ok:true,result});
      }
      if(event.type==="done"||event.type==="error")child.stdin.end();
    }
    const code=await exited;
    const done=events.find(e=>e.type==="done");
    if(interrupt){assert.ok(events.some(e=>e.type==="tool_call"));assert.equal(done,undefined);return {events};}
    assert.equal(code,0,JSON.stringify(events)+"\n"+errors.join(""));
    assert.ok(done,JSON.stringify(events)+"\n"+errors.join(""));
    assert.equal(done.providerError,false,JSON.stringify(done));
    return {done,events};
  }finally{clearTimeout(timeout);child.kill();lines.close()}
}
test("real durable bridge commits model and tool tasks, reopens SQLite and deduplicates submissions",{timeout:70000},async()=>{
  const dir=await mkdtemp(join(tmpdir(),"dominion-durable-test-"));
  const agentDir=join(dir,"config"),sessionDir=join(dir,"sessions");
  await mkdir(agentDir);await mkdir(sessionDir);
  const observed=[];
  let calls=0,tools=0;
  const server=createServer(async(req,res)=>{
    const chunks=[];for await(const chunk of req)chunks.push(chunk);
    const body=JSON.parse(Buffer.concat(chunks).toString());
    observed.push(body);calls++;
    const delta=calls===1?{tool_calls:[{index:0,id:"fixture-call",type:"function",
      function:{name:"workspace_read",arguments:'{"path":"a.txt"}'}}]}:
      {content:calls===2?"FIRST_ANSWER":"SECOND_ANSWER"};
    const events=[{id:"test-"+calls,object:"chat.completion.chunk",created:1,model:"fixture-model",
      choices:[{index:0,delta:{role:"assistant",...delta},finish_reason:null}]},
      {id:"test-"+calls,object:"chat.completion.chunk",created:1,model:"fixture-model",
       choices:[{index:0,delta:{},finish_reason:calls===1?"tool_calls":"stop"}],
       usage:{prompt_tokens:10,completion_tokens:5,total_tokens:15}}];
    res.writeHead(200,{"content-type":"text/event-stream"});
    res.end(events.map(e=>"data: "+JSON.stringify(e)+"\n\n").join("")+"data: [DONE]\n\n");
  });
  await new Promise(resolve=>server.listen(0,"127.0.0.1",resolve));
  try{
    const modelsPath=join(agentDir,"models.json");
    await writeFile(modelsPath,JSON.stringify({providers:{"dominion-route":{api:"openai-completions",
      baseUrl:"http://127.0.0.1:"+server.address().port+"/v1",apiKey:"$DOMINION_PI_API_KEY",
      models:[{id:"fixture-model",reasoning:false,input:["text"],contextWindow:131072,maxTokens:8192}]}}}));
    const config={cwd:dir,agentDir,sessionDir,modelsPath,model:"fixture-model",systemPrompt:"Fixture owner.",
      prompt:"Read a.txt",tools:[{name:"workspace_read",description:"Read a file",
      schema:{type:"object",properties:{path:{type:"string"}},required:["path"],additionalProperties:false}}],
      deferredTools:[],plainMode:false,thinkingRequested:true,initialHistory:[],limits};
    const hostTool=async event=>{
      tools++;assert.equal(event.name,"workspace_read");assert.equal(event.arguments.path,"a.txt");
      return {content:"DURABLE_FILE_EVIDENCE"};
    };
    const first=await execute({...config,requestId:"first",importHistory:true},hostTool,
      {history:[{role:"user",content:"LEGACY_IMPORT_MARKER"}]});
    assert.equal(first.events.filter(e=>e.type==="history_import").length,1);
    assert.equal(first.events.filter(e=>e.type==="ready").length,1);
    assert.equal(first.events.find(e=>e.type==="ready").protocolVersion,1);
    assert.equal(first.events.find(e=>e.type==="ready").runtime,"pi-durable-1.7.0");
    assert.ok(JSON.stringify(observed[0].messages).includes("LEGACY_IMPORT_MARKER"));
    assert.equal(first.done.answer,"FIRST_ANSWER");
    assert.equal(first.events.filter(e=>e.type==="delta").map(e=>e.text).join(""),"FIRST_ANSWER");
    assert.equal(first.done.modelCalls,2);
    assert.equal(first.done.tokensDelta.total,30);
    assert.equal(tools,1);
    assert.ok(JSON.stringify(observed[1].messages).includes("DURABLE_FILE_EVIDENCE"));
    assert.ok((await stat(join(sessionDir,"pi-durable.sqlite"))).size>0);
    const second=await execute({...config,importHistory:true,prompt:"Recall the previous result",requestId:"second"},hostTool);
    assert.equal(second.events.filter(e=>e.type==="history_import").length,0);
    assert.equal(second.done.answer,"SECOND_ANSWER");
    assert.equal(second.done.modelCalls,1);
    assert.ok(JSON.stringify(observed[2].messages).includes("FIRST_ANSWER"));
    assert.equal(second.done.stats.conversationId,first.done.stats.conversationId);
    const duplicate=await execute({...config,prompt:"Recall the previous result",requestId:"second"},hostTool);
    assert.equal(duplicate.done.answer,"SECOND_ANSWER");
    assert.equal(duplicate.done.modelCalls,0);
    assert.equal(duplicate.done.stats.submissionId,second.done.stats.submissionId);
    assert.equal(calls,3);assert.equal(tools,1);
    // Native compaction admits a durable maintenance task, not an ordinary user turn.
    const compactDir=join(dir,"compact");await mkdir(compactDir);
    const longHistory=Array.from({length:40},(_,i)=>({role:i%2?"assistant":"user",
      content:"history "+i+" "+Array.from({length:3000},(_,j)=>"token"+j).join(" ")}));
    const compact=await execute({...config,sessionDir:compactDir,requestId:"compact",
      compactOnly:true,initialHistory:longHistory},hostTool);
    assert.equal(compact.done.answer,null);
    assert.equal(compact.events.filter(e=>e.type==="ready").length,1);
    assert.equal(compact.events.find(e=>e.type==="ready").protocolVersion,1);
    assert.ok(compact.done.stats.compaction.entryId,"Pi must commit an actual summary entry");
    assert.ok(compact.done.stats.compaction.summary.includes("SECOND_ANSWER"));
    assert.equal(compact.done.modelCalls,1);
  }finally{
    await new Promise(resolve=>server.close(resolve));await rm(dir,{recursive:true,force:true});
  }
});

test("upstream Pi read/write/edit/bash execute real effects with owner admission",{timeout:60000},async()=>{
  const dir=await mkdtemp(join(tmpdir(),"pi-native-tools-"));
  const agentDir=join(dir,"config"),sessionDir=join(dir,"sessions");
  await mkdir(agentDir);await mkdir(sessionDir);
  const calls=[
    ["workspace_write",{path:"a.txt",content:"before"}],
    ["workspace_replace",{path:"a.txt",oldText:"before",newText:"after"}],
    ["workspace_read",{path:"a.txt"}],
    ["shell_exec",{command:"printf native-shell"}]
  ];
  let n=0;const observed=[];
  const server=createServer(async(req,res)=>{
    const chunks=[];for await(const chunk of req)chunks.push(chunk);
    observed.push(JSON.parse(Buffer.concat(chunks).toString()));
    const call=calls[n++];
    const delta=call?{tool_calls:[{index:0,id:"native-"+n,type:"function",
      function:{name:call[0],arguments:JSON.stringify(call[1])}}]}:{content:"NATIVE_DONE"};
    res.writeHead(200,{"content-type":"text/event-stream"});
    res.end([ {id:"native-"+n,object:"chat.completion.chunk",created:1,model:"fixture",
      choices:[{index:0,delta:{role:"assistant",...delta},finish_reason:null}]},
      {id:"native-"+n,object:"chat.completion.chunk",created:1,model:"fixture",
      choices:[{index:0,delta:{},finish_reason:call?"tool_calls":"stop"}],
      usage:{prompt_tokens:10,completion_tokens:5,total_tokens:15}}].map(e=>"data: "+JSON.stringify(e)+"\n\n").join("")+"data: [DONE]\n\n");
  });
  await new Promise(resolve=>server.listen(0,"127.0.0.1",resolve));
  try{
    const modelsPath=join(agentDir,"models.json");
    await writeFile(modelsPath,JSON.stringify({providers:{"dominion-route":{api:"openai-completions",
      baseUrl:"http://127.0.0.1:"+server.address().port+"/v1",apiKey:"$DOMINION_PI_API_KEY",
      models:[{id:"fixture",reasoning:false,input:["text"],contextWindow:131072,maxTokens:8192}]}}}));
    const tools=calls.map(([name,args])=>({name,description:name,schema:{type:"object",
      properties:Object.fromEntries(Object.keys(args).map(k=>[k,{type:"string"}])),
      required:Object.keys(args),additionalProperties:false}}));
    const result=await execute({cwd:dir,agentDir,sessionDir,modelsPath,model:"fixture",systemPrompt:"Native coding tools",
      prompt:"Create, edit, read the file and run the shell",tools,nativeLocalTools:true,
      requestId:"native",plainMode:false,thinkingRequested:false,limits:{...limits,maxSteps:8,maxModelCalls:8,maxToolCalls:8}},
      async()=>{throw Error("Native tools must not execute through legacy proxy")});
    assert.equal(result.done.answer,"NATIVE_DONE");
    assert.equal(await readFile(join(dir,"a.txt"),"utf8"),"after",JSON.stringify(result.events));
    const receipts=result.events.filter(e=>e.type==="native_tool_end");
    assert.equal(receipts.length,4);
    assert.ok(receipts.every(e=>e.ok&&!e.outcomeUnknown),JSON.stringify(receipts));
    assert.equal(receipts[2].result.content,"after");
    assert.equal(receipts[3].result.exitCode,0);
    assert.ok(receipts[3].result.stdout.includes("native-shell"));
    assert.equal(n,5);
  }finally{await new Promise(resolve=>server.close(resolve));await rm(dir,{recursive:true,force:true});}
});
