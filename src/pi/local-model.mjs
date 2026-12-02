import {randomUUID} from "node:crypto";
import {mkdir,readFile,rename,writeFile,chmod} from "node:fs/promises";
import {join} from "node:path";
import {getAgentDir} from "@earendil-works/pi-coding-agent";

// DOMINION edits the *official Pi models.json*, then refreshes its native
// ModelRuntime. It never introduces a second model registry or provider API.
const PROVIDER="dominion-local";
let pending=Promise.resolve();
function inputError(message){return Object.assign(new Error(message),{status:400});}
export function validateLocalModel(value){
  if(!value||typeof value!=="object")throw inputError("Local model settings required");
  const id=value.id;
  if(typeof id!=="string"||id.length<1||id.length>140||!/^[A-Za-z0-9._:/-]+$/.test(id))
    throw inputError("Invalid local model ID");
  let address;
  try{address=new URL(value.baseUrl??"http://127.0.0.1:11434/v1");}
  catch{throw inputError("Invalid local model URL");}
  if(address.protocol!=="http:"||
    !["127.0.0.1","localhost","[::1]"].includes(address.hostname.toLowerCase())||
    !address.port||address.username||address.password||address.search||address.hash||
    !["/v1","/v1/"].includes(address.pathname))
    throw inputError("Only loopback OpenAI-compatible /v1 endpoints are supported here");
  const contextWindow=value.contextWindow??32768;
  const maxTokens=value.maxTokens??4096;
  if(!Number.isInteger(contextWindow)||contextWindow<1024||contextWindow>1048576)
    throw inputError("contextWindow must be an integer from 1024 to 1048576");
  if(!Number.isInteger(maxTokens)||maxTokens<128||maxTokens>65536||maxTokens>=contextWindow)
    throw inputError("maxTokens must be smaller than the context window");
  if(value.reasoning!==undefined&&typeof value.reasoning!=="boolean")
    throw inputError("reasoning must be boolean");
  return {id,baseUrl:address.origin+address.pathname.replace(/\/$/,""),
    contextWindow,maxTokens,reasoning:value.reasoning===true};
}
export async function saveLocalPiModel(input,modelRuntime,{agentDir=getAgentDir()}={}){
  const desired=validateLocalModel(input);
  const operate=async()=>{
    const location=join(agentDir,"models.json");
    let document;
    try{document=JSON.parse(await readFile(location,"utf8"));}
    catch(error){
      if(error.code==="ENOENT")document={$schema:"https://pi.dev/schemas/models.schema.json",providers:{}};
      else throw Object.assign(new Error("Cannot modify existing Pi models.json: "+error.message),{status:409});
    }
    if(!document||typeof document!=="object"||Array.isArray(document)||
       !document.providers||typeof document.providers!=="object"||Array.isArray(document.providers))
      throw Object.assign(new Error("Existing Pi models.json provider map is invalid"),{status:409});
    const existing=document.providers[PROVIDER]??{};
    if(!existing||typeof existing!=="object"||Array.isArray(existing))
      throw Object.assign(new Error("Existing Pi local provider is malformed"),{status:409});
    // All entries under one provider share the endpoint. Preserve other Pi
    // providers unmodified; switching the local endpoint is explicit.
    const models=Array.isArray(existing.models)?existing.models.filter(m=>m?.id!==desired.id):[];
    models.push({id:desired.id,name:desired.id,input:["text"],reasoning:desired.reasoning,
      contextWindow:desired.contextWindow,maxTokens:desired.maxTokens,
      cost:{input:0,output:0,cacheRead:0,cacheWrite:0}});
    document.providers[PROVIDER]={...existing,
      name:"DOMINION local OpenAI-compatible",baseUrl:desired.baseUrl,
      api:"openai-completions",apiKey:"local-no-billing",models};
    await mkdir(agentDir,{recursive:true});
    const tmp=location+"."+randomUUID()+".tmp";
    try{
      await writeFile(tmp,JSON.stringify(document,null,2)+"\n",{mode:0o600,flag:"wx"});
      await rename(tmp,location);
      await chmod(location,0o600).catch(()=>{});
      await modelRuntime.refresh({allowNetwork:false});
    }catch(error){
      const {rm}=await import("node:fs/promises");await rm(tmp,{force:true}).catch(()=>{});
      throw error;
    }
    const registered=modelRuntime.getModel(PROVIDER,desired.id);
    if(!registered)throw new Error("Native Pi did not register local model");
    return {provider:PROVIDER,id:desired.id,baseUrl:desired.baseUrl,
      contextWindow:desired.contextWindow,maxTokens:desired.maxTokens};
  };
  const result=pending.then(operate);
  pending=result.catch(()=>{});
  return result;
}
