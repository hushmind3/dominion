// Real Pi Durable against a deterministic local HTTP provider; no paid API.
import test from "node:test";
import assert from "node:assert/strict";
import { mkdtemp, mkdir, rm, writeFile, stat } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";

const runner=fileURLToPath(new URL("./runner.mjs",import.meta.url));
const limits={maxModelCalls:4,maxSteps:4,maxToolCalls:4,maxEstimatedTokens:100000,maxElapsedMs:15000};
async function execute(config,hostTool){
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
      if(event.type==="tool_call"){
        const result=await hostTool(event);
        send({type:"tool_result",id:event.id,ok:true,result});
      }
      if(event.type==="done"||event.type==="error")child.stdin.end();
    }
    const code=await exited;
    const done=events.find(e=>e.type==="done");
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
    const first=await execute({...config,requestId:"first"},hostTool);
    assert.equal(first.done.answer,"FIRST_ANSWER");
    assert.equal(first.events.filter(e=>e.type==="delta").map(e=>e.text).join(""),"FIRST_ANSWER");
    assert.equal(first.done.modelCalls,2);
    assert.equal(first.done.tokensDelta.total,30);
    assert.equal(tools,1);
    assert.ok(JSON.stringify(observed[1].messages).includes("DURABLE_FILE_EVIDENCE"));
    assert.ok((await stat(join(sessionDir,"pi-durable.sqlite"))).size>0);
    const second=await execute({...config,prompt:"Recall the previous result",requestId:"second"},hostTool);
    assert.equal(second.done.answer,"SECOND_ANSWER");
    assert.equal(second.done.modelCalls,1);
    assert.ok(JSON.stringify(observed[2].messages).includes("FIRST_ANSWER"));
    assert.equal(second.done.stats.conversationId,first.done.stats.conversationId);
    const duplicate=await execute({...config,prompt:"Recall the previous result",requestId:"second"},hostTool);
    assert.equal(duplicate.done.answer,"SECOND_ANSWER");
    assert.equal(duplicate.done.modelCalls,0);
    assert.equal(duplicate.done.stats.submissionId,second.done.stats.submissionId);
    assert.equal(calls,3);assert.equal(tools,1);
  }finally{
    await new Promise(resolve=>server.close(resolve));await rm(dir,{recursive:true,force:true});
  }
});
