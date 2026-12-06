// DOMINION local browser launcher. The published Pi Web distribution owns
// the entire model/tool/session/MCP/subagent runtime. No custom agent loop,
// Electron/Tauri build, global npm install, proxy API or credential migration.
import {spawn} from 'node:child_process';
import {prepareAgentFeatures} from './prepare-pi-web-features.mjs';
import {mkdir,open} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {fileURLToPath,pathToFileURL} from 'node:url';

export const PI_WEB_VERSION='0.21.0';
export const PI_VERSION='1.8.0';
const root=fileURLToPath(new URL('../',import.meta.url));

export function launchConfig(env=process.env,base=root){
 const port=Number(env.DOMINION_PI_WEB_PORT||30141);
 if(!Number.isInteger(port)||port<1024||port>65535)throw Error('DOMINION_PI_WEB_PORT must be an integer from 1024 to 65535');
 const defaultProfile=!env.PI_CODING_AGENT_DIR;
 const agentDir=resolve(env.PI_CODING_AGENT_DIR||join(base,'.data','pi-web-agent'));
 const memoryDb=resolve(env.DOMINION_MEMORY_DB||(defaultProfile?join(base,'.data','memory.sqlite'):join(agentDir,'memory.sqlite')));
 return {port,agentDir,defaultProfile,env:{...env,DOMINION_MEMORY_DB:memoryDb,PI_CODING_AGENT_DIR:agentDir,PI_WEB_APP_NAME:'DOMINION',PI_WEB_HOSTNAME:'127.0.0.1',PI_WEB_SKIP_VERSION_CHECK:'1',PI_WEB_NO_OPEN:env.PI_WEB_NO_OPEN||'0'}};
}

export async function prepareProfile(agentDir){
 const dir=join(agentDir,'agents');
 await mkdir(dir,{recursive:true,mode:0o700});
 // Enable the official built-in subagent extension for a new profile only.
 // Respect all pre-existing settings, including an explicit disabled switch.
 let handle;
 try{
  handle=await open(join(dir,'settings.json'),'wx',0o600);
  await handle.writeFile(JSON.stringify({version:1,builtInEnabled:true,maxConcurrent:8},null,2)+'\n');
 }catch(e){if(e.code!=='EEXIST')throw e;}
 finally{await handle?.close();}
}

export function npmInvocation(config){
 const cli=config.env.npm_execpath;
 if(!cli)throw Error('Run this launcher using npm start (npm provides npm_execpath).');
 return {command:process.execPath,args:[cli,'exec','--yes','--package=@agegr/pi-web@'+PI_WEB_VERSION,'--','pi-web','--hostname','127.0.0.1','--port',String(config.port),...(config.env.PI_WEB_NO_OPEN==='1'?['--no-open']:[])]};
}

async function main(){
 const config=launchConfig();
 await prepareProfile(config.agentDir);
 await prepareAgentFeatures(config.agentDir,{defaultProfile:config.defaultProfile});
 const {command,args}=npmInvocation(config);
 console.log('DOMINION / Pi Web '+PI_WEB_VERSION+' / Pi '+PI_VERSION);
 console.log('Local agent profile: '+config.agentDir);
 console.log('Browser: http://127.0.0.1:'+config.port);
 const child=spawn(command,args,{cwd:root,env:config.env,stdio:'inherit',windowsHide:true});
 child.on('error',e=>{console.error(e);process.exitCode=1;});
 child.on('exit',(code,signal)=>{process.exitCode=code??(signal?130:1);});
 for(const signal of ['SIGINT','SIGTERM'])process.once(signal,()=>{if(child.exitCode===null)child.kill(signal);});
}
if(process.argv[1]&&pathToFileURL(resolve(process.argv[1])).href===import.meta.url){
 main().catch(e=>{console.error(e);process.exitCode=1;});
}
