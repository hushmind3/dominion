import { mkdir, readFile, writeFile, rename, mkdtemp, rm } from "node:fs/promises";
import { join } from "node:path";
import { createHash } from "node:crypto";
import { fileURLToPath } from "node:url";
const root=fileURLToPath(new URL("../",import.meta.url));

const resources={
 "index.js":"src/memory/pi-web-extension.mjs",
 "store.mjs":"src/memory/store.mjs",
 "extension.mjs":"src/memory/extension.mjs",
 "package.json":null
};
// Exact Git blob identities of the original shipped extension, not user files.
const original={
 "index.js":"ccce2001edc0aa2be55ccfefebec54de59f4379c",
 "store.mjs":"eaf1da3b7233bef129c771ab769e890d6e398c10",
 "extension.mjs":"9bf822869276aeb59ccfab481e78915a0f9b0fc5"
};
const packageData=Buffer.from('{"type":"module","private":true}\n');
const digest=data=>createHash("sha1").update("blob "+data.length+"\0").update(data).digest("hex");
original["package.json"]=digest(packageData);

async function readOptional(path){
 try{return await readFile(path);}catch(e){if(e.code==="ENOENT")return null;throw e;}
}
async function createOnly(path,data){
 try{await writeFile(path,data,{flag:"wx",mode:0o600});return true;}
 catch(e){if(e.code==="EEXIST")return false;throw e;}
}
// Stage in the same directory/filesystem, then atomically replace one file.
async function replaceFile(path,data,previous){
 const dir=await mkdtemp(path+".stage-");
 try{
  const staged=join(dir,"next");
  await writeFile(staged,data,{flag:"wx",mode:0o600});
  const current=await readOptional(path);
  if(!current||!current.equals(previous))throw Error("Existing DOMINION extension changed during preparation: "+path);
  await rename(staged,path);
 }finally{await rm(dir,{recursive:true,force:true});}
}
async function installMemory(extensionDir){
 const manifestPath=join(extensionDir,".dominion-managed.json");
 const raw=await readOptional(manifestPath);
 const prior=raw?JSON.parse(raw.toString("utf8")):null;
 if(prior&&(prior.version!==1||!prior.files||Object.keys(prior.files).length!==Object.keys(resources).length||Object.keys(resources).some(name=>!/^[a-f0-9]{40}$/.test(prior.files[name]||""))))
  throw Error("Invalid DOMINION managed extension manifest: "+manifestPath);
 const entries=[];
 // Check ALL files first: a customized file must never cause a partial update.
 for(const [name,source] of Object.entries(resources)){
  const data=source?await readFile(join(root,source)):packageData;
  const path=join(extensionDir,name);
  const previous=await readOptional(path);
  if(previous&&!previous.equals(data)&&digest(previous)!==(prior?prior.files[name]:original[name]))
   throw Error("Existing DOMINION extension differs; preserve it and resolve manually: "+path);
  entries.push({name,path,data,previous});
 }
 for(const {path,data,previous} of entries){
  if(!previous){
   if(!await createOnly(path,data))throw Error("Existing DOMINION extension appeared during preparation: "+path);
  }else if(!previous.equals(data))await replaceFile(path,data,previous);
 }
 const next=Buffer.from(JSON.stringify({version:1,files:Object.fromEntries(entries.map(e=>[e.name,digest(e.data)]))},null,2)+"\n");
 if(!raw){
  if(!await createOnly(manifestPath,next))throw Error("Managed extension manifest appeared during preparation: "+manifestPath);
 }else if(!raw.equals(next))await replaceFile(manifestPath,next,raw);
}
export async function prepareAgentFeatures(agentDir,{defaultProfile=false}={}){
 const extensionDir=join(agentDir,"extensions","dominion-memory-v1");
 await mkdir(extensionDir,{recursive:true,mode:0o700});
 await installMemory(extensionDir);
 // Existing user MCP configuration is never overwritten.
 if(defaultProfile)await createOnly(join(agentDir,"mcp.json"),JSON.stringify({
  mcpServers:{dominion_browser:{command:"npx",args:["-y","@playwright/mcp@0.0.79","--headless","--browser","chrome"],exposure:"codemode"}}
 },null,2)+"\n");
}
