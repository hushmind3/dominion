// Two real DOMINION binaries, one local Ollama model, identical isolated tasks.
// No paid API, deterministic fixture or model self-judgment is accepted.
import assert from "node:assert/strict";
import {createServer} from "node:http";
import {spawn} from "node:child_process";
import {mkdtemp,mkdir,readFile,writeFile,rm,realpath} from "node:fs/promises";
import {tmpdir} from "node:os";
import {join,resolve} from "node:path";
import {setTimeout as sleep} from "node:timers/promises";
const env=process.env;
const oldSha=env.BENCH_OLD_SHA??"9ee848c770bd6092bb077604afe2347f7c6ac210";
const newSha=env.BENCH_NEW_SHA;
const model=env.BENCH_MODEL??"qwen3:1.7b";
const ollama=new URL(env.BENCH_OLLAMA??"http://127.0.0.1:11434");
assert.ok(["127.0.0.1","localhost","[::1]"].includes(ollama.hostname),"Only a local model is allowed");
assert.match(oldSha,/^[0-9a-f]{40}$/);
assert.match(newSha??"",/^[0-9a-f]{40}$/);
assert.notEqual(oldSha,newSha);
const engines=[
  {name:"old",sha:oldSha,root:await realpath(env.BENCH_OLD_ROOT),bin:await realpath(env.BENCH_OLD_BINARY)},
  {name:"pi",sha:newSha,root:await realpath(env.BENCH_NEW_ROOT),bin:await realpath(env.BENCH_NEW_BINARY)}
];
const repeats=Number(env.BENCH_REPEATS??1);
const maxMs=Number(env.BENCH_TIMEOUT_MS??300000);
assert.ok(Number.isInteger(repeats)&&repeats>=1&&repeats<=10);
assert.ok(Number.isFinite(maxMs)&&maxMs>=30000&&maxMs<=1800000);
const resultPath=resolve(env.BENCH_OUTPUT??"pi-harness-comparison.json");
const allowedTools=["workspace_read","workspace_write","workspace_replace","workspace_read_range","shell_exec"];
const limits={maxSteps:8,maxModelCalls:8,maxToolCalls:12,tokenBudget:64000,parallelReads:1};
const scenarios=[
 {id:"read-sum-write",files:{"numbers.txt":"alpha=7\nbeta=11\n"},
  prompt:"Read numbers.txt, add the two values, and write result.txt containing only their decimal sum and a newline. Verify the file.",
  expected:{"result.txt":"18\n"},checks:[{type:"file_contains",path:"result.txt",contains:"18"}]},
 {id:"repair-code",files:{"calc.py":"def add(a, b):\n    return a - b\n","test_calc.py":"from calc import add\nassert add(2, 3) == 5\nassert add(-1, 1) == 0\nprint('PASS')\n"},
  prompt:"Fix the incorrect addition function in calc.py without changing test_calc.py. Run python3 test_calc.py to verify.",
  expected:{"calc.py":"def add(a, b):\n    return a + b\n"},checks:[{type:"file_contains",path:"calc.py",contains:"return a + b"},{type:"command_succeeded",command:"python3 test_calc.py"}]},
 {id:"conditional-file",files:{"flags.txt":"mode=production\n"},
  prompt:"Read flags.txt. If mode is production, write HOLD followed by a newline to note.txt; otherwise write READY followed by a newline. Do not modify flags.txt.",
  expected:{"note.txt":"HOLD\n"},checks:[{type:"file_contains",path:"note.txt",contains:"HOLD"}]}
];
async function json(url,body,timeout=15000){
 const response=await fetch(url,{method:body===undefined?"GET":"POST",
   ...(body===undefined?{}:{headers:{"content-type":"application/json"},body:JSON.stringify(body)}),
   signal:AbortSignal.timeout(timeout)});
 const data=await response.json();
 if(!response.ok)throw Error("HTTP "+response.status+" "+url.pathname);
 return data;
}
const modelIdentity=async()=>{
 const tags=await json(new URL("/api/tags",ollama));
 const found=tags.models.find(x=>x.name===model||x.model===model);
 assert.ok(found?.digest,"Requested local model is not installed");
 return {name:model,digest:found.digest,details:found.details,server:await json(new URL("/api/version",ollama))};
};
const identity=await modelIdentity();
const warm=async()=>{
 await json(new URL("/api/generate",ollama),{model,keep_alive:0},300000);
 await json(new URL("/api/generate",ollama),{model,prompt:"warmup",stream:false,keep_alive:"10m",options:{num_predict:1,num_ctx:8192}},300000);
};
async function listen(server){await new Promise((res,rej)=>{server.once("error",rej);server.listen(0,"127.0.0.1",res)});return server.address().port}
async function freePort(){const s=createServer();const p=await listen(s);await new Promise(r=>s.close(r));return p}
function startProxy(){
 const records=[];
 const server=createServer(async(req,res)=>{
  let record;
  try{
   const pathname=new URL(req.url,"http://127.0.0.1").pathname;
   if(!["/v1/models","/v1/chat/completions"].includes(pathname)){res.writeHead(404);res.end();return;}
   const chunks=[];let bytes=0;
   for await(const chunk of req){bytes+=chunk.length;if(bytes>16*1024*1024)throw Error("Request too large");chunks.push(chunk)}
   let body=chunks.length?JSON.parse(Buffer.concat(chunks).toString("utf8")):undefined;
   if(pathname.endsWith("/completions")){
    assert.equal(body.model,model,"Route fallback is forbidden");
    record={status:null,usage:null,requestBytes:bytes,tools:(body.tools??[]).map(t=>t.function?.name),elapsedMs:null};
    records.push(record);record.started=Date.now();
    if(records.length>limits.maxModelCalls){res.writeHead(429);res.end(JSON.stringify({error:"Benchmark model-call limit"}));record.status=429;return}
    body={...body,temperature:0,seed:42,max_tokens:1024,reasoning_effort:"none"};
    delete body.max_completion_tokens;
    if(body.stream)body.stream_options={...(body.stream_options??{}),include_usage:true};
   }
   const upstream=await fetch(new URL(pathname,ollama),{method:req.method,
     headers:{"content-type":"application/json"},...(body===undefined?{}:{body:JSON.stringify(body)}),
     signal:AbortSignal.timeout(maxMs)});
   if(record)record.status=upstream.status;
   const type=upstream.headers.get("content-type")??"application/json";
   res.writeHead(upstream.status,{"content-type":type});
   const capture=payload=>{
    const u=payload?.usage;
    if(record&&Number.isFinite(u?.prompt_tokens)&&Number.isFinite(u?.completion_tokens))
     record.usage={input:u.prompt_tokens,output:u.completion_tokens,total:u.total_tokens??u.prompt_tokens+u.completion_tokens,
       cached:u.prompt_tokens_details?.cached_tokens??null};
   };
   const decoder=new TextDecoder();let buffer="";
   for await(const chunk of upstream.body??[]){
    res.write(chunk);
    if(record){
     buffer+=decoder.decode(chunk,{stream:true});
     if(type.includes("text/event-stream")){
      let pos;while((pos=buffer.indexOf("\n"))>=0){
       const line=buffer.slice(0,pos).trim();buffer=buffer.slice(pos+1);
       if(line.startsWith("data:")&&line.slice(5).trim()!=="[DONE]"){
        try{capture(JSON.parse(line.slice(5)))}catch{}
       }
      }
     }
    }
   }
   if(record&&!type.includes("text/event-stream")){try{capture(JSON.parse(buffer))}catch{}}
   res.end();
  }catch(error){if(record)record.transportError=String(error.message).slice(0,200);
   if(!res.headersSent)res.writeHead(502);res.end();
  }finally{if(record){record.elapsedMs=Date.now()-record.started;delete record.started;}}
 });
 return {server,records};
}
async function run(engine,scenario,repeat){
 const root=await mkdtemp(join(tmpdir(),"dominion-ab-"));
 const work=join(root,"workspace"),data=join(root,"data"),web=join(root,"web"),home=join(root,"home");
 await Promise.all([work,data,web,home].map(p=>mkdir(p)));
 await Promise.all(Object.entries(scenario.files).map(([path,content])=>writeFile(join(work,path),content)));
 const proxy=startProxy();let child,job,health,started,finished,error;
 const log=[];let exact=false,unchanged=false;
 try{
  await warm();
  const modelPort=await listen(proxy.server);
  const port=await freePort(),origin=new URL("http://127.0.0.1:"+port);
  const api=(path,body)=>json(new URL(path,origin),body);
  child=spawn(engine.bin,[],{cwd:engine.root,stdio:["ignore","pipe","pipe"],detached:process.platform!=="win32",
    env:{...env,DOMINION_PORT:String(port),DOMINION_DATA:data,DOMINION_WORKSPACE:work,
      DOMINION_WEB:web,DOMINION_HOME:home,DOMINION_NO_REEXEC:"1",
      DOMINION_PI_BRIDGE:join(engine.root,"pi-bridge","runner.mjs")}});
  for(const stream of [child.stdout,child.stderr])stream.on("data",x=>{log.push(x.toString().slice(-1000));if(log.length>12)log.shift()});
  const until=Date.now()+30000;
  while(Date.now()<until){
   if(child.exitCode!==null)throw Error("Backend exited before health");
   try{health=await api("/api/health");if(health.ok)break}catch{}
   await sleep(200);
  }
  assert.equal(health?.binaryBuildSha,engine.sha,"Running binary revision mismatch");
  const status=await api("/api/status");
  assert.equal(await realpath(status.workspace),await realpath(work),"Unsafe workspace");
  assert.equal(await realpath(status.data),await realpath(data),"Unsafe data directory");
  // Auto-approval applies only to the isolated, ephemeral test server.
  await api("/api/policy",{autoApproveAll:true});
  const provider=await api("/api/providers",{name:"Isolated real-model benchmark",kind:"openai",enabled:true,
    baseUrl:"http://127.0.0.1:"+modelPort+"/v1",apiKey:"local",model,toolMode:"native",
    capabilities:{toolCalling:true,contextTokens:8192,maxOutputTokens:1024,reasoningSupported:true}});
  assert.ok(provider.id);
  started=Date.now();
  job=await api("/api/jobs",{kind:"prompt",input:{prompt:scenario.prompt,providerId:provider.id,model,
    thinking:false,toolsEnabled:true,toolsExecutionEnabled:true,allowedTools,allowFallback:false,
    ownerInstructions:"Use only the supplied workspace files and the specified tools. /no_think",
    requireEvidence:true,acceptanceChecks:scenario.checks,...limits}});
  const deadline=started+maxMs;
  while(Date.now()<deadline&&!["completed","failed","cancelled","needs_review","interrupted"].includes(job.status)){
   await sleep(500);job=await api("/api/jobs/"+encodeURIComponent(job.id));
  }
  finished=Date.now();
  if(!["completed","failed","cancelled","needs_review","interrupted"].includes(job.status)){
   error="timeout";await api("/api/jobs/"+encodeURIComponent(job.id)+"/cancel",{}).catch(()=>{});
  }
  exact=(await Promise.all(Object.entries(scenario.expected).map(async([p,wanted])=>
    (await readFile(join(work,p),"utf8").catch(()=>null))===wanted))).every(Boolean);
  unchanged=(await Promise.all(Object.entries(scenario.files).filter(([p])=>!(p in scenario.expected)).map(async([p,wanted])=>
    (await readFile(join(work,p),"utf8").catch(()=>null))===wanted))).every(Boolean);
 }catch(e){error=String(e.message).slice(0,300);finished=Date.now();}
 finally{
  if(child&&child.exitCode===null){
   try{if(process.platform==="win32")child.kill();else process.kill(-child.pid,"SIGTERM")}catch{}
   await Promise.race([new Promise(r=>child.once("exit",r)),sleep(2000)]);
   try{if(child.exitCode===null){if(process.platform==="win32")child.kill();else process.kill(-child.pid,"SIGKILL")}}catch{}
  }
  proxy.server.closeAllConnections?.();await new Promise(r=>proxy.server.close(r));
  await rm(root,{recursive:true,force:true});
 }
 const records=proxy.records;
 const usageExact=records.length>0&&records.every(r=>r.usage!==null);
 const totals=usageExact?records.reduce((a,r)=>({input:a.input+r.usage.input,output:a.output+r.usage.output,total:a.total+r.usage.total}),{input:0,output:0,total:0}):null;
 return {engine:engine.name,sha:engine.sha,scenario:scenario.id,repeat,
   success:!error&&job?.status==="completed"&&exact&&unchanged,
   artifactExact:exact,originalsUnchanged:unchanged,status:job?.status??"startup_failed",
   elapsedMs:started?finished-started:null,modelCalls:records.length,tokens:totals,usageExact,
   requests:records,error:error??null};
}
const report={protocol:"dominion-pi-ab-v1",identity,limits,repeats,scenarios:scenarios.map(s=>s.id),runs:[]};
for(let repeat=0;repeat<repeats;repeat++){
 for(let i=0;i<scenarios.length;i++){
  for(const e of (i+repeat)%2?[...engines].reverse():engines){
   const result=await run(e,scenarios[i],repeat+1);report.runs.push(result);
   console.log(JSON.stringify(result));
   await writeFile(resultPath,JSON.stringify(report,null,2)+"\n");
  }
 }
}
assert.equal((await modelIdentity()).digest,identity.digest,"Model changed during A/B test");
report.summary=engines.map(e=>{
 const rows=report.runs.filter(r=>r.engine===e.name);
 const elapsed=rows.map(r=>r.elapsedMs).filter(Number.isFinite).sort((a,b)=>a-b);
 const mid=Math.floor(elapsed.length/2);
 return {engine:e.name,sha:e.sha,successes:rows.filter(r=>r.success).length,total:rows.length,
  modelCalls:rows.reduce((a,r)=>a+r.modelCalls,0),
  exactUsageRuns:rows.filter(r=>r.usageExact).length,
  tokens:rows.every(r=>r.usageExact)?rows.reduce((a,r)=>a+r.tokens.total,0):null,
  medianElapsedMs:elapsed.length?(elapsed.length%2?elapsed[mid]:(elapsed[mid-1]+elapsed[mid])/2):null};
});
await writeFile(resultPath,JSON.stringify(report,null,2)+"\n");
console.log(JSON.stringify(report.summary,null,2));
if(report.runs.every(r=>r.status==="startup_failed"))process.exitCode=1;
