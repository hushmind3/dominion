// Fairness-focused paired model judge on the SAME immutable scenarios.
// Stock Pi runs all tools/model calls. This module only controls cases,
// records provider-reported usage, and independently compares file oracles.
import {readFile,writeFile,mkdir} from 'node:fs/promises';
import {resolve,join} from 'node:path';
import {fileURLToPath,pathToFileURL} from 'node:url';
import {evaluate,validateCases} from './evaluate.mjs';

const finite=n=>typeof n==='number'&&Number.isFinite(n)&&n>=0;
const prices=['input','cacheRead','cacheWrite','output'];
const orderKeys=new Set(['providerId','model','name','priceKrwPerMillion']);
export function validateModels(models){
 if(!Array.isArray(models)||models.length<2||models.length>8)throw Error('Paired judge requires 2..8 model configurations');
 const ids=new Set();
 return models.map(m=>{
  if(!m||typeof m!=='object'||Object.keys(m).some(k=>!orderKeys.has(k))||
    typeof m.providerId!=='string'||!m.providerId.trim()||m.providerId.length>128||
    typeof m.model!=='string'||!m.model.trim()||m.model.length>256||
    m.name!==undefined&&(typeof m.name!=='string'||m.name.length>128))throw Error('Invalid paired model');
  const id=m.providerId+'/'+m.model;if(ids.has(id))throw Error('Duplicate paired model: '+id);ids.add(id);
  if(m.priceKrwPerMillion!==undefined&&
    (!m.priceKrwPerMillion||typeof m.priceKrwPerMillion!=='object'||
     Object.keys(m.priceKrwPerMillion).some(k=>!prices.includes(k))||
     !prices.every(k=>finite(m.priceKrwPerMillion[k]))))throw Error('Explicit KRW token prices must include input/cacheRead/cacheWrite/output');
  return {...m};
 });
}
const sum=(rows,k)=>rows.every(r=>finite(r?.usage?.[k]))?rows.reduce((n,r)=>n+r.usage[k],0):null;
export function scoreModel(report,model){
 const results=report.results||[],done=results.filter(x=>x.passed===true);
 const tokens=Object.fromEntries(prices.map(k=>[k,sum(results,k==='input'?'inputTokens':k==='output'?'outputTokens':k==='cacheRead'?'cacheReadTokens':'cacheWriteTokens')]));
 const known=prices.every(k=>tokens[k]!==null),costKrw=known&&model.priceKrwPerMillion
  ?Math.round(prices.reduce((n,k)=>n+tokens[k]*model.priceKrwPerMillion[k]/1_000_000,0)*100)/100:null;
 const latency=results.map(x=>x.elapsedMs).filter(finite).sort((a,b)=>a-b);
 const percentile=p=>latency.length?latency[Math.min(latency.length-1,Math.ceil(p*latency.length)-1)]:null;
 const inputTotal=known?tokens.input+tokens.cacheRead+tokens.cacheWrite:0;
 return {providerId:model.providerId,model:model.model,name:model.name||model.model,
  evaluated:results.length,passed:done.length,passRate:results.length?done.length/results.length:null,
  medianMs:percentile(.5),p95Ms:percentile(.95),costKrw,cacheHitRate:inputTotal>0?tokens.cacheRead/inputTotal:null,
  providerUsageKnown:known,providerReportedTokens:tokens};
}
export function compareReports(reports,models){
 if(reports.length!==models.length)throw Error('Paired report count mismatch');
 const ids=reports[0]?.results?.map(x=>x.id);
 if(!ids?.length||reports.some(r=>JSON.stringify(r.results?.map(x=>x.id))!==JSON.stringify(ids)))throw Error('Model reports must use identical scenario IDs and order');
 const scores=reports.map((r,i)=>scoreModel(r,models[i]));
 const pairs=[];
 for(let a=0;a<scores.length;a++)for(let b=a+1;b<scores.length;b++){
  const wins=[0,0],ties=[];
  for(let i=0;i<ids.length;i++){
   const x=Boolean(reports[a].results[i].passed),y=Boolean(reports[b].results[i].passed);
   if(x===y){ties.push(ids[i]);continue}wins[x?0:1]++;
  }
  pairs.push({left:scores[a].providerId+'/'+scores[a].model,right:scores[b].providerId+'/'+scores[b].model,
   leftWins:wins[0],rightWins:wins[1],ties:ties.length,identicalCases:ids.length});
 }
 return {format:'dominion-stock-pi-paired-v1',verifiedCases:ids.length,models:scores,pairs,
  declaration:'Results use independent artifact checks. Missing native usage or KRW price is null, not zero. No performance rank is inferred from a fixture.'};
}
export async function runPaired({models,cases,allowEffects=false,workspace,base,fetcher,run=evaluate}={}){
 models=validateModels(models);
 cases=validateCases(cases??JSON.parse(await readFile(new URL('../evaluation/cases.json',import.meta.url),'utf8')));
 if(!allowEffects)return {dryRun:true,modelCount:models.length,caseCount:cases.length,plannedCalls:models.length*cases.length,models:models.map(m=>({providerId:m.providerId,model:m.model,hasKrwRate:!!m.priceKrwPerMillion})),caseIds:cases.map(x=>x.id)};
 const reports=[];
 for(const m of models)reports.push(await run({allowEffects:true,workspace,base,fetcher,cases,modelSelection:{providerId:m.providerId,model:m.model}}));
 return {...compareReports(reports,models),runIds:reports.map(r=>r.runId),workspaces:reports.map(r=>r.workspace)};
}
async function main(){
 const allowEffects=process.argv.includes('--allow-effects'),dry=process.argv.includes('--dry-run');
 if(!allowEffects&&!dry)throw Error('Explicitly select --allow-effects or --dry-run');
 const index=process.argv.indexOf('--models-file');
 const file=index>=0&&process.argv[index+1]?resolve(process.argv[index+1]):null;
 const models=JSON.parse(file?await readFile(file,'utf8'):process.env.DOMINION_EVAL_MODELS||'null');
 const result=await runPaired({models,allowEffects});
 if(!dry){
  const dest=process.env.DOMINION_EVAL_PAIR_REPORT&&resolve(process.env.DOMINION_EVAL_PAIR_REPORT);
  if(dest){await mkdir(resolve(dest,'..'),{recursive:true});await writeFile(dest,JSON.stringify(result,null,2)+'\n',{flag:'wx',mode:0o600});}
 }
 console.log(JSON.stringify(result,null,2));
 if(allowEffects&&result.models.some(x=>x.passed!==x.evaluated))process.exitCode=1;
}
if(process.argv[1]&&pathToFileURL(resolve(process.argv[1])).href===import.meta.url)main().catch(error=>{console.error(error);process.exitCode=2});
