// Portable PC package: only tracked application sources, never user profiles,
// keys, database files, build cache or a second model/tool/session engine.
import {cp,mkdir,mkdtemp,readdir,lstat,readFile,writeFile,rm} from 'node:fs/promises';
import {createHash,randomUUID} from 'node:crypto';
import {spawnSync} from 'node:child_process';
import {resolve,join,relative,basename,sep} from 'node:path';
import {fileURLToPath,pathToFileURL} from 'node:url';
const root=fileURLToPath(new URL('../',import.meta.url));
const entries=['package.json','package-lock.json','README.md','AGENTS.md','src','web','scripts','docs','evaluation','start-dominion.cmd','start-dominion.command','start-dominion.sh'];
const ignore=(path)=>/^(?:node_modules|dist|\.git|\.data|artifacts|coverage|\.next|\.turbo|tmp)$/.test(basename(path))||
 /^(?:auth\.json|\.env(?:\..*)?|.*\.sqlite(?:-(?:wal|shm))?|.*\.db|.*\.key|.*\.pem|.*\.p12)$/i.test(basename(path));
const hash=buf=>createHash('sha256').update(buf).digest('hex');
async function collect(path,out){
 for(const name of (await readdir(path)).sort()){
  const absolute=join(path,name),stat=await lstat(absolute);
  if(stat.isSymbolicLink())throw Error('Refusing linked package input: '+name);
  if(stat.isDirectory())await collect(absolute,out);
  else if(stat.isFile()){
   const bytes=await readFile(absolute);
   out.push({path:relative(pathRoot,absolute).split(sep).join('/'),sha256:hash(bytes),bytes:bytes.length});
  }else throw Error('Unsupported package input: '+name);
 }
}
let pathRoot;
export async function packagePortable(output=join(root,'artifacts')){
 const destination=resolve(output),inRepo=relative(root,destination);
 if(!inRepo.startsWith('..')&&!inRepo.includes(':')&&
    (inRepo===''||entries.some(p=>inRepo===p||inRepo.startsWith(p+sep))))
    throw Error('Output cannot overlap packaged source files');
 await mkdir(destination,{recursive:true,mode:0o700});
 const stage=await mkdtemp(join(destination,'.dominion-portable-'));
 try{
  const project=join(stage,'DOMINION');
  await mkdir(project,{mode:0o700});
  for(const p of entries){
   const from=join(root,p),to=join(project,p);
   const stat=await lstat(from);
   if(stat.isSymbolicLink())throw Error('Refusing linked source');
   await cp(from,to,{recursive:stat.isDirectory(),force:false,errorOnExist:true,filter:src=>!ignore(src)});
  }
  pathRoot=project;
  const inventory=[];
  await collect(project,inventory);
  const manifest={format:'dominion-pc-portable-v1',engine:'stock Pi 1.8.0 / Pi Web 0.21.0',createdAt:new Date().toISOString(),node:'>=24',files:inventory};
  await writeFile(join(project,'SHA256-MANIFEST.json'),JSON.stringify(manifest,null,2)+'\n',{flag:'wx'});
  const outputName='DOMINION-branch3-portable.tar.gz',archive=join(destination,outputName);
  // tar is available on supported desktop platforms and on CI runners.
  const r=spawnSync('tar',['-czf',archive,'-C',stage,'DOMINION'],{encoding:'utf8',timeout:180000});
  if(r.error||r.status!==0)throw Error('Portable bundle failed: '+(r.stderr||r.error?.message||r.status));
  return {archive,files:inventory.length,sha256:hash(await readFile(archive))};
 }finally{pathRoot=undefined;await rm(stage,{recursive:true,force:true})}
}
async function main(){
 const idx=process.argv.indexOf('--output');
 const result=await packagePortable(idx>=0?process.argv[idx+1]:undefined);
 console.log(JSON.stringify(result));
}
if(process.argv[1]&&pathToFileURL(resolve(process.argv[1])).href===import.meta.url)main().catch(e=>{console.error(e);process.exitCode=1});
