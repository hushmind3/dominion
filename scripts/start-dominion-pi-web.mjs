// Launch the upstream runtime plus the existing DOMINION frontend only.
import {spawn} from 'node:child_process';
import {access,mkdir,writeFile} from 'node:fs/promises';
import {installPiPackages} from './install-pi-packages.mjs';
import {fileURLToPath} from 'node:url';
import {join} from 'node:path';
import {launchConfig} from './start-pi-web.mjs';
const root=fileURLToPath(new URL('../',import.meta.url));
const config=launchConfig();
const cli=config.env.npm_execpath;
if(!cli)throw Error('Use npm start');
const children=new Set();
function run(args,env=config.env){const p=spawn(process.execPath,[cli,...args],{cwd:root,env,stdio:'inherit',windowsHide:true});children.add(p);p.once('exit',()=>children.delete(p));return p}
function wait(p){return new Promise((ok,fail)=>{p.once('error',fail);p.once('exit',(code,signal)=>code===0?ok():fail(Error('Process exited: '+(signal||code))))})}
function stop(){for(const p of children)p.kill()}
for(const s of ['SIGINT','SIGTERM'])process.once(s,stop);
try{
 // Install the pinned upstream packages once for our default profile; respect external profiles.
 if(!process.env.PI_CODING_AGENT_DIR){
  const marker=join(config.agentDir,'.dominion-stock-setup-v2');
  let ready=false;try{await access(marker);ready=true}catch(e){if(e.code!=='ENOENT')throw e}
  if(!ready){await installPiPackages(config);await mkdir(config.agentDir,{recursive:true});await writeFile(marker,'2\n',{flag:'wx',mode:0o600})}
 }
 try{await access(join(root,'web','node_modules','vite','bin','vite.js'))}catch{await wait(run(['--prefix','web','ci']))}
 const backend=spawn(process.execPath,[join(root,'scripts','start-pi-web.mjs')],{cwd:root,env:{...config.env,PI_WEB_NO_OPEN:'1'},stdio:'inherit',windowsHide:true});children.add(backend);backend.once('exit',()=>children.delete(backend));
 const backendExit=wait(backend);
 // A stopped backend must not be mistaken for a running one.
 await Promise.race([backendExit.then(()=>{throw Error('Pi Web stopped')}),(async()=>{for(let i=0;i<120;i++){try{const r=await fetch('http://127.0.0.1:'+config.port+'/api/agent/running',{signal:AbortSignal.timeout(1500)});if(r.ok&&Array.isArray((await r.json()).runningSessionIds))return}catch{}await new Promise(r=>setTimeout(r,1000))}throw Error('Pi Web startup timed out')})()]);
 const front=spawn(process.execPath,[join(root,'web','node_modules','vite','bin','vite.js'),'--host','127.0.0.1','--port','4322','--strictPort',...(config.env.PI_WEB_NO_OPEN==='1'?[]:['--open'])],{cwd:join(root,'web'),env:{...config.env,VITE_DOMINION_PI_WEB:'1'},stdio:'inherit',windowsHide:true});children.add(front);front.once('exit',()=>children.delete(front));
 console.log('DOMINION GUI: http://127.0.0.1:4322');
 await Promise.race([backendExit,wait(front)]);
}catch(e){console.error(e);process.exitCode=1}finally{stop()}
