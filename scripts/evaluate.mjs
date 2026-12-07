// Deterministic artifact oracle for real DOMINION jobs executed by stock Pi.
import {readFile,writeFile,realpath,lstat,stat,mkdir,mkdtemp} from 'node:fs/promises';
import {randomUUID,createHash} from 'node:crypto';
import {resolve,relative,isAbsolute,join,sep,dirname} from 'node:path';
import {fileURLToPath,pathToFileURL} from 'node:url';
const checks={fileExists:'file_exists',fileAbsent:'file_absent',fileContains:'file_contains',fileSha256:'file_exists',jsonFieldEquals:'file_exists',fileChanged:'file_changed'};
const terminal=new Set(['completed','failed','cancelled','needs_review']);
export function validateCases(cases){
 if(!Array.isArray(cases)||!cases.length)throw Error('Missing evaluation cases');
 const ids=new Set();
 for(const c of cases){
  if(!c||typeof c.id!=='string'||!/^[a-z0-9_-]{2,64}$/.test(c.id)||ids.has(c.id)||typeof c.prompt!=='string'||!c.prompt.trim()||!Array.isArray(c.checks)||!c.checks.length||c.checks.length>20)throw Error('Invalid scenario');
  ids.add(c.id);
  for(const k of c.checks)if(!k||!Object.hasOwn(checks,k.kind)||typeof k.path!=='string'||!k.path.trim()||k.path.includes('\0')||isAbsolute(k.path)||/^[a-zA-Z]:/.test(k.path)||k.path.split(/[\\/]/).includes('..')||(k.kind==='fileContains'&&typeof k.contains!=='string')||(k.kind==='fileSha256'&&!/^[a-f0-9]{64}$/i.test(k.contains))||(k.kind==='jsonFieldEquals'&&typeof k.field!=='string'))throw Error('Invalid artifact check: '+c.id);
  const seeds=c.fixtures??[];
  if(!Array.isArray(seeds)||seeds.length>100)throw Error('Invalid case fixtures: '+c.id);
  const names=new Set();
  for(const f of seeds){
   if(!f||typeof f.path!=='string'||!f.path.trim()||f.path.includes('\0')||f.path.includes('\\')||isAbsolute(f.path)||/^[a-zA-Z]:/.test(f.path)||f.path.split('/').some(x=>!x||x==='.'||x==='..')||typeof f.content!=='string'||Buffer.byteLength(f.content)>256*1024||names.has(f.path))throw Error('Unsafe case fixture: '+c.id);
   names.add(f.path);
  }
  for(const k of c.checks)if(k.kind==='fileChanged'&&!names.has(k.path))throw Error('fileChanged requires a seeded fixture: '+c.id);
 }
 return cases;
}
export function acceptanceCriteria(list){
 const seen=new Set(),out=[];
 for(const k of list){
  const row={type:checks[k.kind],path:k.path,...(k.kind==='fileContains'?{contains:k.contains}:{})},key=JSON.stringify(row);
  if(!seen.has(key)){out.push(row);seen.add(key)}
 }
 return out;
}
export async function verifyArtifact(workspace,check){
 const root=await realpath(workspace),file=resolve(root,check.path),rel=relative(root,file);
 if(!rel||rel==='..'||rel.startsWith('..'+sep)||isAbsolute(rel))return {ok:false,error:'path escapes workspace'};
 try{
  let cursor=file;
  while(cursor!==root){
   const st=await lstat(cursor).catch(e=>e.code==='ENOENT'?null:Promise.reject(e));
   if(st?.isSymbolicLink())return {ok:false,error:'symlink path'};
   cursor=resolve(cursor,'..');
  }
  const resolved=await realpath(file),part=relative(root,resolved);
  if(!part||part==='..'||part.startsWith('..'+sep)||isAbsolute(part))return {ok:false,error:'redirected file'};
  const info=await stat(resolved);
  if(check.kind==='fileAbsent')return {ok:false,error:'file exists'};
  if(!info.isFile()||info.size>16*1024*1024)return {ok:false,error:'invalid file'};
  if(check.kind==='fileExists')return {ok:true};
  const data=await readFile(resolved);
  if(check.kind==='fileContains')return {ok:data.includes(Buffer.from(check.contains))};
  if(check.kind==='fileSha256')return {ok:createHash('sha256').update(data).digest('hex')===check.contains.toLowerCase()};
  if(check.kind==='fileChanged')return {ok:/^[a-f0-9]{64}$/.test(check.baselineSha256||'')&&createHash('sha256').update(data).digest('hex')!==check.baselineSha256};
  if(check.kind==='jsonFieldEquals'){
   const value=JSON.parse(data.toString('utf8'));
   return {ok:value!=null&&typeof value==='object'&&Object.hasOwn(value,check.field)&&Object.is(value[check.field],check.equals)};
  }
  return {ok:false,error:'unsupported check'};
 }catch(e){return {ok:e?.code==='ENOENT'&&check.kind==='fileAbsent',...(e?.code==='ENOENT'?{}:{error:String(e.message||e)})}}
}
export function nativeUsage(data){
 const messages=data?.context?.messages;
 if(!Array.isArray(messages))return {providerCalls:null,cacheHitRate:null};
 const uses=messages.filter(m=>m.role==='assistant'&&m.usage);
 const sum=name=>uses.length&&uses.every(m=>Number.isFinite(m.usage[name])&&m.usage[name]>=0)?uses.reduce((total,m)=>total+m.usage[name],0):null;
 const input=sum('input'),cached=sum('cacheRead'),written=sum('cacheWrite'),output=sum('output');
 const total=input!==null&&cached!==null&&written!==null?input+cached+written:null;
 return {providerCalls:uses.length,inputTokens:input,cacheReadTokens:cached,cacheWriteTokens:written,outputTokens:output,cacheHitRate:total>0?cached/total:null};
}
export async function evaluate({allowEffects=false,workspace=process.env.DOMINION_WORKSPACE||'.',base=process.env.DOMINION_URL||'http://127.0.0.1:4322',cases,fetcher=fetch,modelSelection}={}){
 cases=cases??JSON.parse(await readFile(new URL('../evaluation/cases.json',import.meta.url),'utf8'));
 validateCases(cases);
 const server=new URL(base);
 if(server.protocol!=='http:'||!['127.0.0.1','localhost'].includes(server.hostname)||server.pathname!=='/'||server.username||server.password)throw Error('Evaluation requires local DOMINION server');
 const root=await realpath(resolve(workspace));
 if(!allowEffects)return {dryRun:true,caseCount:cases.length,caseIds:cases.map(c=>c.id)};
 const providerId=modelSelection?.providerId??process.env.DOMINION_EVAL_PROVIDER,model=modelSelection?.model??process.env.DOMINION_EVAL_MODEL;
 if(modelSelection&&(!providerId||!model||typeof providerId!=='string'||typeof model!=='string'||providerId.length>128||model.length>256))throw Error('Explicit paired model selection requires providerId and model');
 if(Boolean(providerId)!==Boolean(model))throw Error('Provide both provider and model or neither');
 const timeout=Number(process.env.DOMINION_EVAL_TIMEOUT_MS||600000);
 if(!Number.isSafeInteger(timeout)||timeout<10000||timeout>3600000)throw Error('Invalid evaluation timeout');
 const id=randomUUID(),isolated=await mkdtemp(join(root,'.dominion-eval-')),results=[];
 async function api(path,body){
  const response=await fetcher(new URL(path,server),{method:body===undefined?'GET':'POST',...(body===undefined?{}:{headers:{'content-type':'application/json'},body:JSON.stringify(body)}),redirect:'error',signal:AbortSignal.timeout(30000)});
  const data=await response.json();if(!response.ok)throw Error('HTTP '+response.status+': '+String(data.error||'Pi request failed'));
  return data;
 }
 for(const scenario of cases){
  const path=join(isolated,scenario.id);await mkdir(path,{mode:0o700});
  const started=Date.now();let jobId=null,job=null,error=null,resultsOfChecks=[],usage=null;
  // Seed only the isolated case workspace. The original project is untouched.
  for(const seed of scenario.fixtures||[]){
   const file=join(path,...seed.path.split('/'));await mkdir(dirname(file),{recursive:true,mode:0o700});
   await writeFile(file,seed.content,{flag:'wx',mode:0o600});
  }
  const preparedChecks=await Promise.all(scenario.checks.map(async k=>k.kind==='fileChanged'?
   {...k,baselineSha256:createHash('sha256').update(await readFile(join(path,k.path))).digest('hex')}:k));
  try{
   const created=await api('/product-api/jobs',{kind:'prompt',input:{prompt:scenario.prompt,workspaceDir:path,successCriteria:acceptanceCriteria(scenario.checks),toolsEnabled:true,...(providerId?{providerId,model}:{})}});
   jobId=created.id;if(!jobId)throw Error('Product job ID missing');
   for(;;){
    job=await api('/product-api/jobs/'+encodeURIComponent(jobId));
    if(terminal.has(job.status))break;
    if(Date.now()-started>timeout){await api('/product-api/jobs/'+encodeURIComponent(jobId)+'/cancel',{}).catch(()=>{});throw Error('Timed out; work effects require manual inspection')}
    await new Promise(r=>setTimeout(r,1000));
   }
   resultsOfChecks=await Promise.all(preparedChecks.map(c=>verifyArtifact(path,c)));
   if(job.nativeSessionId)try{usage=nativeUsage(await api('/pi-api/sessions/'+encodeURIComponent(job.nativeSessionId)+'?tail=1000&tree=summary'))}catch{}
  }catch(e){error=String(e.message||e)}
  const passed=job?.status==='completed'&&job.result?.taskOutcome==='succeeded'&&resultsOfChecks.length===scenario.checks.length&&resultsOfChecks.every(c=>c.ok)&&!error;
  const result={id:scenario.id,passed,jobId,piSessionId:job?.nativeSessionId||null,status:job?.status||'not_started',taskOutcome:job?.result?.taskOutcome||null,elapsedMs:Date.now()-started,checks:resultsOfChecks,usage,workspace:path,error};
  results.push(result);console.log(JSON.stringify(result));
 }
 const report={runId:id,engine:'stock Pi Web 0.21.0 / Pi 1.8.0',providerId:providerId||'Pi default',model:model||'Pi default',workspace:isolated,success:results.filter(r=>r.passed).length,total:results.length,results};
 const destination=join(isolated,'results.json');await writeFile(destination,JSON.stringify(report,null,2)+'\n',{flag:'wx',mode:0o600});
 console.log('Results saved:',destination);return report;
}
async function main(){
 if(!process.argv.includes('--allow-effects')&&!process.argv.includes('--dry-run'))throw Error('Pass --dry-run or --allow-effects (live Pi tools and model charges).');
 const report=await evaluate({allowEffects:process.argv.includes('--allow-effects')});
 console.log(JSON.stringify(report.dryRun?report:{success:report.success,total:report.total,workspace:report.workspace}));
 if(!report.dryRun&&report.success!==report.total)process.exitCode=1;
}
if(process.argv[1]&&pathToFileURL(resolve(process.argv[1])).href===import.meta.url)main().catch(e=>{console.error(e);process.exitCode=2});
