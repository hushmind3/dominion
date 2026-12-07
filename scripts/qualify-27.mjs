// All 27 product areas must have a real source and executable regression
// contract. A green fixture suite is NOT a claim of external real-world proof.
import {readFile,stat,mkdir,writeFile} from 'node:fs/promises';
import {join,resolve,dirname} from 'node:path';
import {spawnSync} from 'node:child_process';
import {fileURLToPath,pathToFileURL} from 'node:url';
const root=fileURLToPath(new URL('../',import.meta.url));
const manifest=new URL('../evaluation/qualification-27.json',import.meta.url);
export async function validateQualifications(rows,{dir=root}={}){
 if(!Array.isArray(rows)||rows.length!==27||rows.some((r,i)=>r.id!==i+1))throw Error('All numbered 1..27 qualifications are mandatory');
 const suite=new Set();
 for(const r of rows){
  if(typeof r.title!=='string'||!r.title||typeof r.liveGate!=='string'||!r.liveGate||
   !Array.isArray(r.sources)||!r.sources.length||!Array.isArray(r.tests)||!r.tests.length)throw Error('Incomplete area '+r.id);
  for(const name of [...r.sources,...r.tests]){
   if(typeof name!=='string'||!name||name.startsWith('/')||name.includes('\\')||name.split('/').includes('..')||
    !name.startsWith('src/')&&!name.startsWith('scripts/')&&!name.startsWith('web/')&&!name.startsWith('test/'))throw Error('Invalid source path '+name);
   const file=await stat(join(dir,name)).catch(()=>null);
   if(!file?.isFile())throw Error('Missing executable product evidence '+r.id+': '+name);
  }
  for(const name of r.tests)suite.add(name);
 }
 return [...suite].sort();
}
export async function qualify27({runTests=false,rows,dir=root,execute=spawnSync}={}){
 rows??=JSON.parse(await readFile(manifest,'utf8'));
 const files=await validateQualifications(rows,{dir});
 if(!runTests)return {product:'DOMINION PC/stock Pi',areas:27,mode:'plan-only',testFiles:files.length,
  externalEvidence:'not tested',items:rows.map(r=>({id:r.id,area:r.title,state:'unverified',liveGate:r.liveGate}))};
 const run=execute(process.execPath,['--test',...files],{cwd:dir,encoding:'utf8',maxBuffer:8*1024*1024,timeout:240000});
 const passed=!run.error&&run.status===0;
 return {product:'DOMINION PC/stock Pi',areas:27,mode:'unit-and-contract',passed,
  testFiles:files.length,exitCode:run.status,stderr:String(run.stderr||'').slice(-9000),stdoutTail:String(run.stdout||'').slice(-18000),
  externalEvidence:'unverified (physical PCs, paid models, real credentials and long-term recovery are not available in this test)',
  items:rows.map(r=>({id:r.id,area:r.title,state:passed?'contract-suite-passed':'contract-suite-failed',
   tests:r.tests,liveGate:r.liveGate,realWorldProven:false}))};
}
async function main(){
 const live=process.argv.includes('--run-tests'),plan=process.argv.includes('--plan');
 if(!plan&&!live)throw Error('Use --plan or --run-tests to qualify all 27 product areas');
 const result=await qualify27({runTests:live});
 const file=resolve(root,'artifacts','qualification-27.json');
 await mkdir(dirname(file),{recursive:true,mode:0o700});
 await writeFile(file,JSON.stringify(result,null,2)+'\n',{mode:0o600});
 console.log(JSON.stringify({areas:result.areas,mode:result.mode,passed:result.passed??null,files:result.testFiles,report:file,externalEvidence:result.externalEvidence}));
 if(live&&!result.passed){console.error(result.stdoutTail,result.stderr);process.exitCode=1}
}
if(process.argv[1]&&pathToFileURL(resolve(process.argv[1])).href===import.meta.url)main().catch(e=>{console.error(e);process.exitCode=2});
