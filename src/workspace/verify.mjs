import {createHash} from "node:crypto";
import {readFile,stat} from "node:fs/promises";
import {resolveSafe} from "./files.mjs";

const KINDS=new Set(["fileExists","fileAbsent","fileContains","fileSha256","jsonFieldEquals"]);
export async function verifyArtifacts(workspace,checks){
  if(!Array.isArray(checks)||checks.length<1||checks.length>16)
    throw Object.assign(new Error("1 to 16 artifact checks required"),{status:400});
  const results=[];
  for(const check of checks){
    if(!check||typeof check.path!=="string"||!KINDS.has(check.kind)||check.path.length>1024)
      throw Object.assign(new Error("Invalid artifact check"),{status:400});
    let ok=false,reason=null;
    try{
      // Reuse the same canonical path, symlink and hidden-secret checks.
      const artifact=await resolveSafe(workspace,check.path);
      const info=await stat(artifact.canonical);
      if(!info.isFile())throw Object.assign(new Error("Not a file"),{status:400});
      if(check.kind==="fileExists")ok=true;
      else if(check.kind==="fileAbsent")reason="file still exists";
      else if(info.size>16777216)reason="Artifact larger than 16 MB verification limit";
      else if(check.kind==="fileContains"&&typeof check.contains==="string"&&check.contains.length<=10000)
        ok=(await readFile(artifact.canonical,"utf8")).includes(check.contains);
      else if(check.kind==="fileSha256"&&typeof check.equals==="string")
        ok=createHash("sha256").update(await readFile(artifact.canonical)).digest("hex")===check.equals;
      else if(check.kind==="jsonFieldEquals"&&typeof check.field==="string"){
        const data=JSON.parse(await readFile(artifact.canonical,"utf8"));
        ok=data!==null&&typeof data==="object"&&Object.hasOwn(data,check.field)&&
          Object.is(data[check.field],check.equals);
      }
      if(!ok&&!reason)reason="artifact content did not match";
    }catch(error){
      if(error.status===404&&check.kind==="fileAbsent")ok=true;
      else reason=error.message??String(error);
    }
    results.push({kind:check.kind,path:check.path,ok,reason:ok?null:reason});
  }
  return {passed:results.every(item=>item.ok),checks:results};
}
