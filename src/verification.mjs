import { createHash } from "node:crypto";
import { lstat, readFile, realpath, stat } from "node:fs/promises";
import { isAbsolute, relative, resolve, win32, dirname } from "node:path";

const KINDS=new Set(["fileExists","fileAbsent","fileContains","fileSha256","jsonFieldEquals"]);
const MAX_BYTES=16*1024*1024;
function within(root,path){
  const part=relative(root,path);
  return part===""||(!part.startsWith(".."+(process.platform==="win32"?"\\":"/"))&&part!==".."&&!isAbsolute(part));
}
export function validateChecks(value){
  if(value===undefined||value===null)return [];
  if(!Array.isArray(value)||value.length>8)throw new TypeError("checks must be an array of at most 8 items");
  return value.map((item,index)=>{
    if(!item||typeof item!=="object"||Array.isArray(item))throw new TypeError(`check ${index} must be an object`);
    const {kind,path,contains,field,equals}=item;
    if(!KINDS.has(kind))throw new TypeError(`Invalid check kind at ${index}`);
    if(typeof path!=="string"||!path||path.length>512||path.includes("\0")||isAbsolute(path)||win32.isAbsolute(path))
      throw new TypeError(`Invalid relative check path at ${index}`);
    if((kind==="fileContains"&&(typeof contains!=="string"||!contains||contains.length>4096))||
       (kind==="fileSha256"&&(typeof contains!=="string"||!/^[0-9a-f]{64}$/i.test(contains))))
      throw new TypeError(`Invalid contains/hash at ${index}`);
    if(kind==="jsonFieldEquals"&&(!/^[a-zA-Z_][a-zA-Z0-9_]{0,79}$/.test(field??"")||
      !Object.hasOwn(item,"equals")||
      !["string","number","boolean"].includes(typeof equals)||
      (typeof equals==="string"&&equals.length>2000)||
      (typeof equals==="number"&&!Number.isFinite(equals)))) {
      throw new TypeError(`Invalid JSON field or expected value at ${index}`);
    }
    return {kind,path,...(kind==="fileContains"||kind==="fileSha256"?{contains}: {}),
      ...(kind==="jsonFieldEquals"?{field,equals}:{})};
  });
}
async function safeTarget(root,path){
  const target=resolve(root,path);
  if(!within(root,target))throw Error("Check path escapes workspace");
  let cursor=target;
  for(;;){
    try{
      const canonical=await realpath(cursor);
      if(!within(root,canonical))throw Error("Check path resolves outside workspace");
      return target;
    }catch(error){
      if(error?.code!=="ENOENT")throw error;
      if(cursor===root)throw Error("Workspace not found");
      const parent=dirname(cursor);
      if(parent===cursor)throw Error("Workspace path cannot be verified");
      cursor=parent;
    }
  }
}
export async function verifyChecks(workspace,raw){
  const checks=validateChecks(raw);
  if(!checks.length)return {verified:null,checks:[]};
  const root=await realpath(workspace);
  const results=[];
  for(const check of checks){
    try{
      const path=await safeTarget(root,check.path);
      const info=await lstat(path).catch(error=>{if(error?.code==="ENOENT")return null;throw error;});
      let ok=false;
      let observed;
      if(check.kind==="fileAbsent")ok=info===null;
      else if(check.kind==="fileExists")ok=!!info?.isFile();
      else if(info?.isFile()){
        const resolved=await realpath(path);
        if(!within(root,resolved))throw Error("Check target escaped workspace");
        const size=(await stat(path)).size;
        if(size>MAX_BYTES)throw Error("File exceeds verification limit");
        const bytes=await readFile(path);
        if(check.kind==="fileContains")ok=bytes.toString("utf8").includes(check.contains);
        else if(check.kind==="jsonFieldEquals"){
          const document=JSON.parse(bytes.toString("utf8"));
          ok=document!==null&&typeof document==="object"&&!Array.isArray(document)
            &&Object.hasOwn(document,check.field)&&Object.is(document[check.field],check.equals);
        }else{
          observed=createHash("sha256").update(bytes).digest("hex");
          ok=observed.toLowerCase()===check.contains.toLowerCase();
        }
      }
      results.push({kind:check.kind,path:check.path,ok,...(observed?{observed}:{})});
    }catch(error){
      results.push({kind:check.kind,path:check.path,ok:false,error:String(error?.message??error)});
    }
  }
  return {verified:results.every(x=>x.ok),checks:results};
}
