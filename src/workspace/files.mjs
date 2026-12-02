import {readFile,readdir,realpath,stat} from "node:fs/promises";
import {isAbsolute,join,relative,resolve,sep} from "node:path";

const HIDDEN=new Set([".git","node_modules",".data",".env",".env.local","auth.json","credentials.json"]);
const MAX_ENTRIES=400,MAX_PREVIEW=196608;
const hidden=name=>HIDDEN.has(name)||/^\.env(?:\.|$)/.test(name);
function cleanRelative(input="."){
  if(typeof input!=="string"||input.length>1024||input.includes("\0"))
    throw Object.assign(new Error("Invalid workspace path"),{status:400});
  if(isAbsolute(input)||input.split(/[\\/]/).some(part=>part===".."||hidden(part)))
    throw Object.assign(new Error("Forbidden workspace path"),{status:403});
  return input;
}
function contained(root,target){
  const rel=relative(root,target);
  return rel===""||(!rel.startsWith(".."+sep)&&rel!==".."&&!isAbsolute(rel));
}
export async function resolveSafe(workspace,input){
  const root=await realpath(workspace);
  const userPath=cleanRelative(input);
  const target=resolve(root,userPath);
  if(!contained(root,target))throw Object.assign(new Error("Forbidden workspace path"),{status:403});
  let canonical;
  try{canonical=await realpath(target);}
  catch(error){if(error.code==="ENOENT")throw Object.assign(new Error("Workspace path not found"),{status:404});throw error;}
  if(!contained(root,canonical))throw Object.assign(new Error("Workspace link leaves workspace"),{status:403});
  return {root,canonical,rel:relative(root,canonical)||"."};
}
export async function listFiles(workspace,input="."){
  const {root,canonical,rel}=await resolveSafe(workspace,input);
  const info=await stat(canonical);
  if(!info.isDirectory())throw Object.assign(new Error("Not a directory"),{status:400});
  const dirents=await readdir(canonical,{withFileTypes:true});
  const entries=[];
  for(const ent of dirents){
    if(hidden(ent.name))continue;
    const path=join(canonical,ent.name);
    let st;
    try{
      const actual=await realpath(path);
      if(!contained(root,actual))continue;
      st=await stat(actual);
    }catch{continue;}
    entries.push({name:ent.name,path:relative(root,path),kind:st.isDirectory()?"directory":st.isFile()?"file":"other",size:st.isFile()?st.size:null});
  }
  entries.sort((a,b)=>Number(b.kind==="directory")-Number(a.kind==="directory")||a.name.localeCompare(b.name));
  return {path:rel,parent:rel==="."?null:(relative(root,resolve(canonical,".."))||"."),
    entries:entries.slice(0,MAX_ENTRIES),truncated:entries.length>MAX_ENTRIES};
}
export async function readWorkspaceFile(workspace,input){
  const {canonical,rel}=await resolveSafe(workspace,input);
  const info=await stat(canonical);
  if(!info.isFile())throw Object.assign(new Error("Not a file"),{status:400});
  if(info.size>MAX_PREVIEW)throw Object.assign(new Error("File too large to preview"),{status:413});
  const raw=await readFile(canonical);
  if(raw.includes(0))throw Object.assign(new Error("Binary file cannot be previewed as text"),{status:415});
  return {path:rel,size:info.size,text:raw.toString("utf8")};
}
