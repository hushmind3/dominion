// Thin authority/contract adapter around the *unmodified* upstream coding tools.
// No alternate file editor, reader, or command runner.
import { createReadTool, createWriteTool, createEditTool, createBashTool } from "@earendil-works/pi-durable/tools";
import { NodeExecutionEnv } from "@earendil-works/pi-durable/env/node";
import { defineTool } from "@earendil-works/pi-durable";
import { realpath,lstat } from "node:fs/promises";
import { resolve,dirname,basename } from "node:path";

const localNames=new Set(["workspace_read","workspace_write","workspace_replace","file_read","file_write","shell_exec"]);
export const isLocalTool=name=>localNames.has(name);
const readOnly=name=>name.endsWith("_read");
async function canonical(path){
  try{return await realpath(path)}catch(error){
    if(error.code!=="ENOENT")throw error;
    try{await lstat(path);throw Error("Unresolved symbolic link")}catch(e){if(e.code!=="ENOENT")throw e;}
    const parent=dirname(path);
    if(parent===path)throw error;
    return resolve(await canonical(parent),basename(path));
  }
}
function scopedEnv(cwd,path){
  const env=new NodeExecutionEnv({cwd});
  if(!path)return env;
  const approved=resolve(path);
  // Resolve the single approved file, not any of Pi's alternate filename
  // spellings. Recheck existing ancestors immediately before filesystem I/O.
  env.absolutePath=async()=>({ok:true,value:approved});
  for(const method of ["openBinaryReader","readTextFile","fileInfo","writeFile"]){
    const original=env[method].bind(env);
    env[method]=async(candidate,...rest)=>{
      if(resolve(candidate)!==approved||await canonical(approved)!==approved)
        throw Error("Approved file path changed");
      return original(approved,...rest);
    };
  }
  const exists=env.exists.bind(env);
  env.exists=async(candidate,...rest)=>resolve(candidate)===approved?exists(approved,...rest):{ok:true,value:false};
  return env;
}
function safeShellEnv(execution){
  // Pi model credentials are not inherited by a tool child process.
  execution.inheritEnv=false;
  for(const name of ["PATH","HOME","USER","LOGNAME","LANG","LC_ALL","TERM","TMPDIR",
    "TMP","TEMP","SystemRoot","SYSTEMROOT","ComSpec","COMSPEC","PATHEXT","USERPROFILE",
    "APPDATA","LOCALAPPDATA","HOMEDRIVE","HOMEPATH"]){
    if(process.env[name])execution.env[name]=process.env[name];
  }
}
export function createLocalTool(spec,deferred,requestHost,config){
  const name=spec.name;
  const upstream=readOnly(name)?createReadTool():name==="workspace_replace"?createEditTool():
    name==="shell_exec"?createBashTool({prepare:safeShellEnv}):createWriteTool();
  return defineTool({
    ...upstream,name,description:upstream.description,parameters:spec.schema,
    // The compatibility schema receives oldText/newText; let the native
    // editor receive its own canonical arguments only inside execute.
    prepareArguments:undefined,
    ...(deferred?{deferred:true}:{}),replay:"unsafe",executionMode:"sequential",
    async execute(args,api,context){
      const id=String(api.taskId);
      const permit=await requestHost({type:"native_tool_begin",id,name,arguments:args},"native_tool_permit",context.abortSignal);
      if(!permit.ok||permit.result?.nativePermit!==true)throw Error(permit.error||"Native tool not approved");
      let env, result, receipt={}, error, unknown=false;
      try{
        const path=permit.result.path?await canonical(resolve(permit.result.path)):null;
        // Workspace paths are already canonicalized by Rust's authority gate.
        if(name.startsWith("workspace_")&&path!==resolve(permit.result.path))
          throw Error("Workspace path changed after approval");
        env=scopedEnv(permit.result.cwd??config.cwd,path);
        const input=readOnly(name)?{path}:name==="workspace_replace"?
          {path,edits:[{oldText:args.oldText,newText:args.newText}]}:
          name==="shell_exec"?{command:args.command,timeout:120}:{path,content:args.content};
        result=await upstream.execute(input,{...api,env},context);
        if(readOnly(name)){
          receipt={path,content:typeof result.structuredOutput==="string"?result.structuredOutput:
            (result.output??[]).filter(p=>p.type==="text").map(p=>p.text).join(""),isError:result.isError===true};
        }else if(name==="shell_exec"){
          receipt={exitCode:result.structuredOutput?.exitCode??null,stdout:result.structuredOutput?.output??"",
            stderr:"",truncated:result.structuredOutput?.truncated===true,isError:result.isError===true};
        }else{
          receipt={path,written:result.isError!==true,isError:result.isError===true,
            ...(name==="workspace_replace"?{replaced:result.isError!==true,diff:result.details?.diff}:{} )};
        }
        if(result.isError)error="Pi coding tool reported failure";
      }catch(e){
        error=String(e instanceof Error?e.message:e).slice(0,1200);
        unknown=!readOnly(name);
        receipt={error};
      }finally{
        await env?.cleanup(context);
      }
      const settled=await requestHost({type:"native_tool_end",id,ok:!error,
        result:receipt,error,outcomeUnknown:unknown},"native_tool_settled");
      if(!settled.ok)throw Error("Native Pi tool receipt not settled");
      if(!result)throw Error(error||"Native Pi tool failed");
      return result;
    }
  });
}
