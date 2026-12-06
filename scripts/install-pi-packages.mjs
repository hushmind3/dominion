// Experimental opt-in only. These pinned packages are NOT approved for default deployment.
// Use the original Pi CLI/package manager, never copy or modify extension source.
import {spawn} from 'node:child_process';
import {resolve,join} from 'node:path';
import {mkdir,open,readFile} from 'node:fs/promises';
import {fileURLToPath,pathToFileURL} from 'node:url';
import {launchConfig,PI_VERSION} from './start-pi-web.mjs';
export const PI_PACKAGES=Object.freeze([
 'git:github.com/linellazatin/openpi-memory@3e461c03d5f8b8ce6eba7329a8bcc3215d6bb581',
 'git:github.com/offbynan/pi-routines@7844025a63016f239eb6d4e0f9b671d8f2d55b74'
]);
export function installInvocation(config,source){
 if(!PI_PACKAGES.includes(source))throw Error('Unknown pinned Pi package');
 const cli=config.env.npm_execpath;
 if(!cli)throw Error('Use npm run setup:pi:experimental');
 return {command:process.execPath,args:[cli,'exec','--yes','--package=@earendil-works/pi-coding-agent@'+PI_VERSION,'--','pi','install',source]};
}
export async function installPiPackages(config=launchConfig()){
 await mkdir(config.agentDir,{recursive:true,mode:0o700});
 for(const source of PI_PACKAGES){
  // Respect existing packages, including user-disabled and manually pinned versions.
  let settings={};try{settings=JSON.parse(await readFile(join(config.agentDir,'settings.json'),'utf8'))}catch(e){if(e.code!=='ENOENT')throw e}
  const identity=s=>String(s||'').replace(/@[a-f0-9]{40}$/,'');
  if((settings.packages||[]).some(p=>identity(typeof p==='string'?p:p.source)===identity(source)))continue;
  const {command,args}=installInvocation(config,source);
  await new Promise((ok,fail)=>{
   const child=spawn(command,args,{cwd:fileURLToPath(new URL('../',import.meta.url)),env:config.env,stdio:'inherit',windowsHide:true});
   child.once('error',fail);
   child.once('exit',(code,signal)=>code===0?ok():fail(Error('Pi install failed: '+source+' ('+(signal||code)+')')));
  });
 }
 // Use the native Pi MCP configuration format. Never modify an existing file.
 let handle;
 try{
  handle=await open(join(config.agentDir,'mcp.json'),'wx',0o600);
  await handle.writeFile(JSON.stringify({mcpServers:{browser:{command:'npx',args:['-y','@playwright/mcp@0.0.79','--headless','--browser','chrome'],exposure:'codemode'}}},null,2)+'\n');
 }catch(e){if(e.code!=='EEXIST')throw e}finally{await handle?.close()}
}
if(process.argv[1]&&pathToFileURL(resolve(process.argv[1])).href===import.meta.url){
 if(!process.env.PI_CODING_AGENT_DIR){console.error('Set PI_CODING_AGENT_DIR to a dedicated experimental profile before installing.');process.exitCode=1;}
 else installPiPackages().catch(e=>{console.error(e);process.exitCode=1});
}
