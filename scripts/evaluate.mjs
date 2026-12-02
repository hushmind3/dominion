import { readFile,writeFile,stat,realpath } from "node:fs/promises";
import { createHash,randomUUID } from "node:crypto";
import { resolve,relative,isAbsolute } from "node:path";
const base=process.env.DOMINION_URL??"http://127.0.0.1:4322";
const workspace=await realpath(resolve(process.env.DOMINION_WORKSPACE??"."));
if(!process.argv.includes("--allow-effects")){
  console.error("Evaluation runs real Pi tools and may incur model charges. Use --allow-effects deliberately.");
  process.exitCode=2;
}else{
  const cases=JSON.parse(await readFile(new URL("../evaluation/cases.json",import.meta.url),"utf8"));
  const runId=randomUUID().slice(0,8),results=[];
  async function request(path,options){
    const r=await fetch(base+path,options);
    const data=await r.json();
    if(!r.ok)throw Error(data.error??"HTTP "+r.status);
    return data;
  }
  async function verify(check){
    const target=resolve(workspace,check.path),part=relative(workspace,target);
    if(part===".."||part.startsWith("../")||isAbsolute(part))return {ok:false,error:"path outside workspace"};
    try{
      const canonical=await realpath(target);
      const rel=relative(workspace,canonical);
      if(rel===".."||rel.startsWith("../")||isAbsolute(rel))return {ok:false,error:"symlink outside workspace"};
      const info=await stat(canonical);
      if(check.kind==="fileAbsent")return {ok:false,error:"still exists"};
      if(!info.isFile()||info.size>16777216)return {ok:false,error:"not a file or too large"};
      if(check.kind==="fileExists")return {ok:true};
      const bytes=await readFile(canonical);
      if(check.kind==="fileContains")return {ok:bytes.toString("utf8").includes(check.contains)};
      if(check.kind==="fileSha256")return {ok:createHash("sha256").update(bytes).digest("hex")===check.contains};
      if(check.kind==="jsonFieldEquals"){
        const data=JSON.parse(bytes.toString("utf8"));
        return {ok:Object.hasOwn(data,check.field)&&Object.is(data[check.field],check.equals)};
      }
      return {ok:false,error:"unsupported check"};
    }catch(error){
      if(error?.code==="ENOENT")return {ok:check.kind==="fileAbsent"};
      return {ok:false,error:String(error?.message??error)};
    }
  }
  for(const scenario of cases){
    const id="eval_"+runId+"_"+scenario.id;
    const started=Date.now();let answer="",checks=[],tokens=0,error=null;
    try{
      const sent=await request("/api/sessions/"+id+"/messages",{
        method:"POST",headers:{"content-type":"application/json"},body:JSON.stringify({text:scenario.prompt})
      });
      answer=sent.answer??"";
      checks=await Promise.all(scenario.checks.map(verify));
      const transcript=await request("/api/sessions/"+id+"/messages");
      tokens=(transcript.stats?.tokens?.input??0)+(transcript.stats?.tokens?.output??0);
    }catch(e){error=String(e.message??e);}
    const passed=!!checks.length&&checks.every(c=>c.ok)&&!error;
    const result={id:scenario.id,passed,elapsedMs:Date.now()-started,tokens,checks,error,answer:answer.slice(0,1000)};
    results.push(result);console.log(JSON.stringify(result));
  }
  const summary={runId,success:results.filter(r=>r.passed).length,total:results.length,results};
  const file="evaluation-results-"+runId+".json";
  await writeFile(file,JSON.stringify(summary,null,2)+"\n");
  console.log("Saved:",file);
  process.exitCode=summary.success===summary.total?0:1;
}
