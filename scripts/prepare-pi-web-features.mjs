import { mkdir, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
const root=fileURLToPath(new URL("../",import.meta.url));

// Only create missing config. Existing user files and settings are never overwritten.
async function createOnly(path,data){
 try{await writeFile(path,data,{flag:"wx",mode:0o600});return true;}
 catch(e){if(e.code==="EEXIST")return false;throw e;}
}
export async function prepareAgentFeatures(agentDir,{defaultProfile=false}={}){
 const extensionDir=join(agentDir,"extensions","dominion-memory-v1");
 await mkdir(extensionDir,{recursive:true,mode:0o700});
 const resources={
  "index.js":"src/memory/pi-web-extension.mjs",
  "store.mjs":"src/memory/store.mjs",
  "extension.mjs":"src/memory/extension.mjs",
  "package.json":null
 };
 for(const [name,source] of Object.entries(resources)){
  const data=source?await readFile(join(root,source)):Buffer.from('{"type":"module","private":true}\n');
  const target=join(extensionDir,name);
  if(!await createOnly(target,data)){
   const current=await readFile(target);
   if(!current.equals(data))throw Error("Existing DOMINION extension differs; preserve it and resolve manually: "+target);
  }
 }
 // The Pi Web native MCP host reads <agent-dir>/mcp.json. Default codemode
 // exposure is lazy. Playwright is the exact upstream PUI stack's package.
 // Browser automation, not desktop screen/mouse capture.
 if(defaultProfile)await createOnly(join(agentDir,"mcp.json"),JSON.stringify({
  mcpServers:{dominion_browser:{command:"npx",args:["-y","@playwright/mcp@0.0.79","--headless","--browser","chrome"],exposure:"codemode"}}
 },null,2)+"\n");
}
