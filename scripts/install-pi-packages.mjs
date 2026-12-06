// Use the original Pi CLI/package manager, never copy or modify extension source.
import {spawn} from 'node:child_process';
import {resolve} from 'node:path';
import {fileURLToPath,pathToFileURL} from 'node:url';
import {launchConfig,PI_VERSION} from './start-pi-web.mjs';
export const PI_PACKAGES=Object.freeze([
 'git:github.com/linellazatin/openpi-memory@3e461c03d5f8b8ce6eba7329a8bcc3215d6bb581'
]);
export function installInvocation(config,source){
 if(!PI_PACKAGES.includes(source))throw Error('Unknown pinned Pi package');
 const cli=config.env.npm_execpath;
 if(!cli)throw Error('Use npm run setup:pi');
 return {command:process.execPath,args:[cli,'exec','--yes','--package=@earendil-works/pi-coding-agent@'+PI_VERSION,'--','pi','install',source]};
}
export async function installPiPackages(config=launchConfig()){
 for(const source of PI_PACKAGES){
  const {command,args}=installInvocation(config,source);
  await new Promise((ok,fail)=>{
   const child=spawn(command,args,{cwd:fileURLToPath(new URL('../',import.meta.url)),env:config.env,stdio:'inherit',windowsHide:true});
   child.once('error',fail);
   child.once('exit',(code,signal)=>code===0?ok():fail(Error('Pi install failed: '+source+' ('+(signal||code)+')')));
  });
 }
}
if(process.argv[1]&&pathToFileURL(resolve(process.argv[1])).href===import.meta.url){
 installPiPackages().catch(e=>{console.error(e);process.exitCode=1});
}
