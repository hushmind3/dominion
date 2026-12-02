import { readFile, writeFile } from "node:fs/promises";
import { randomUUID } from "node:crypto";

const BASE=process.env.DOMINION_URL??"http://127.0.0.1:4322";
const explicit=process.argv.includes("--allow-effects");
if(!explicit){
  console.error("Pi evaluation writes actual workspace files and may bill the configured provider.");
  console.error("Re-run with --allow-effects after starting the local Pi server and reviewing its tool permissions.");
  process.exitCode=2;
}else{
  const cases=JSON.parse(await readFile(new URL("../evaluation/cases.json",import.meta.url),"utf8"));
  const runId=randomUUID().slice(0,8);
  const results=[];
  let beforeTokens=0;
  let afterTokens=0;
  function tokens(value){
    return Object.values(value?.models??{}).reduce((sum,model)=>sum+(model?.totalTokens??0),0);
  }
  async function get(path,options){
    const r=await fetch(BASE+path,options);
    const value=await r.json();
    return {status:r.status,value};
  }
  console.log("Pi native acceptance evaluation:",runId);
  for(const test of cases){
    const session="eval_"+runId+"_"+test.id;
    const started=performance.now();
    let result;
    let usage;
    try{
      const initial=await get("/api/sessions/"+session+"/usage");
      beforeTokens+=tokens(initial.value);
      result=await get("/api/sessions/"+session+"/messages",{
        method:"POST",headers:{"content-type":"application/json"},
        body:JSON.stringify({text:test.prompt,requestId:"eval_"+runId,checks:test.checks})
      });
      usage=await get("/api/sessions/"+session+"/usage");
      afterTokens+=tokens(usage.value);
    }catch(error){
      result={status:0,value:{status:"transport_failed",reason:String(error)}};
    }
    const tookMs=Math.round(performance.now()-started);
    const passed=result.value?.verified===true&&result.value?.status==="completed";
    results.push({id:test.id,passed,status:result.value?.status??"transport_failed",
      httpStatus:result.status,tookMs,checks:result.value?.checkResults??[],
      reason:result.value?.reason??null});
    console.log(JSON.stringify(results.at(-1)));
  }
  const summary={runId,provider:(await get("/api/health")).value.model,
    successful:results.filter(r=>r.passed).length,total:results.length,
    elapsedMs:results.reduce((n,r)=>n+r.tookMs,0),
    estimatedTokens:afterTokens-beforeTokens,results};
  const file="evaluation-results-"+runId+".json";
  await writeFile(file,JSON.stringify(summary,null,2)+"\n");
  console.log("Saved",file);
  process.exitCode=summary.successful===summary.total?0:1;
}
