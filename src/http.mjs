import { createServer } from "node:http";
import {makeSharedUiRoutes} from "./shared-ui.mjs";
import { readFile,stat } from "node:fs/promises";
import { extname,resolve,sep } from "node:path";
import { fileURLToPath } from "node:url";
import { sessionName,requestText } from "./config.mjs";
import {listFiles,readWorkspaceFile} from "./workspace/files.mjs";
import {verifyArtifacts} from "./workspace/verify.mjs";
const defaultRoot=resolve(fileURLToPath(new URL("../web/dist/",import.meta.url)));
const sharedRoot=resolve(fileURLToPath(new URL("../web/dist/",import.meta.url)));
const mime={".html":"text/html; charset=utf-8",".js":"text/javascript; charset=utf-8",
  ".css":"text/css; charset=utf-8",".svg":"image/svg+xml",".ico":"image/x-icon",
  ".png":"image/png",".woff2":"font/woff2"};
function send(res,status,data,type="application/json; charset=utf-8"){
  res.writeHead(status,{"content-type":type,"cache-control":"no-store","x-content-type-options":"nosniff",
    "content-security-policy":"default-src 'self'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self' data:; object-src 'none'; base-uri 'none'"});
  res.end(type.startsWith("application/json")?JSON.stringify(data):data);
}
async function readJson(req){
  if(!req.headers["content-type"]?.startsWith("application/json"))
    throw Object.assign(new Error("JSON body required"),{status:415});
  const chunks=[];let size=0;
  for await(const chunk of req){
    size+=chunk.length;
    if(size>70000)throw Object.assign(new Error("Request too large"),{status:413});
    chunks.push(chunk);
  }
  try{return JSON.parse(Buffer.concat(chunks).toString("utf8"));}
  catch{throw new TypeError("Invalid JSON");}
}
async function staticFile(url,res,root=defaultRoot){
  const target=resolve(root,"."+url.pathname);
  if(target!==root&&!target.startsWith(root+sep))return send(res,403,{error:"Forbidden"});
  let file=target===root?resolve(root,"index.html"):target;
  const info=await stat(file).catch(e=>{if(e.code==="ENOENT")return null;throw e;});
  if(!info?.isFile()){
    if(extname(url.pathname))return send(res,404,{error:"Not found"});
    file=resolve(root,"index.html");
  }
  try{return send(res,200,await readFile(file),mime[extname(file)]??"application/octet-stream");}
  catch(e){if(e.code==="ENOENT")return send(res,404,{error:"Build frontend first with npm run build"});throw e;}
}
export function makeHttpServer(pi,config={workspace:process.cwd()}){
  const shared=makeSharedUiRoutes(pi,config,{send,readJson});
  return createServer(async(req,res)=>{
    try{
      const host=req.headers.host??"";let parsed;
      try{parsed=new URL("http://"+host);}catch{return send(res,403,{error:"Invalid host"});}
      if(!["localhost","127.0.0.1","[::1]"].includes(parsed.hostname.toLowerCase()))
        return send(res,403,{error:"Localhost only"});
      if(req.headers.origin&&req.headers.origin!=="http://"+host)
        return send(res,403,{error:"Cross-origin request rejected"});
      const url=new URL(req.url??"/","http://localhost");
      if(url.pathname.startsWith("/api/shared/"))return await shared(req,res,url);
      // Exact branch2 web source uses /api/*; route it to the existing UI adapter.
      if(config.sharedUi&&url.pathname.startsWith("/api/")){
        url.pathname="/api/shared/"+url.pathname.slice(5);
        return await shared(req,res,url);
      }
      if(req.method==="GET"&&url.pathname==="/api/health")
        return send(res,200,{status:"ready",runtime:"pi-coding-agent",native:true});
      if(req.method==="GET"&&url.pathname==="/api/sessions")
        return send(res,200,{sessions:await pi.list()});
      if(req.method==="GET"&&url.pathname==="/api/memory"){
        const q=url.searchParams.get("q");
        const limit=Math.min(200,Math.max(1,Number(url.searchParams.get("limit")??100)||100));
        return send(res,200,{facts:q?pi.memorySearch(q,Math.min(limit,40)):pi.memoryList(limit)});
      }
      if(req.method==="POST"&&url.pathname==="/api/memory"){
        const input=await readJson(req);
        return send(res,201,pi.memoryRemember(input));
      }
      const memoryMatch=/^\/api\/memory\/([0-9a-f-]{36})(?:\/(revisions))?$/.exec(url.pathname);
      if(memoryMatch){
        const id=memoryMatch[1];
        if(req.method==="GET"&&memoryMatch[2]==="revisions")
          return send(res,200,{revisions:pi.memoryRevisions(id)});
        if(req.method==="PATCH"&&!memoryMatch[2])
          return send(res,200,pi.memoryEdit(id,await readJson(req)));
        if(req.method==="DELETE"&&!memoryMatch[2])
          return send(res,200,pi.memoryForget(id));
        return send(res,405,{error:"Method not allowed"});
      }
      if(req.method==="GET"&&url.pathname==="/api/models")
        return send(res,200,{models:await pi.availableModels()});
      if(req.method==="POST"&&url.pathname==="/api/models/local"){
        const input=await readJson(req);
        return send(res,200,await pi.configureLocalModel(input));
      }
      if(req.method==="POST"&&url.pathname==="/api/models/runtime-key"){
        const input=await readJson(req);
        return send(res,200,await pi.configureRuntimeKey(input?.provider,input?.key));
      }
      if(req.method==="DELETE"&&url.pathname==="/api/models/runtime-key"){
        const input=await readJson(req);
        return send(res,200,await pi.removeRuntimeKey(input?.provider));
      }
      if(req.method==="GET"&&url.pathname==="/api/workspace/list")
        return send(res,200,await listFiles(config.workspace,url.searchParams.get("path")??"."));
      if(req.method==="GET"&&url.pathname==="/api/workspace/read")
        return send(res,200,await readWorkspaceFile(config.workspace,url.searchParams.get("path")));
      const match=/^\/api\/sessions\/([a-zA-Z0-9_-]{1,64})(?:\/(messages|events|abort|model|resources|thinking|compact|reload|tree|navigate|ui|ui-answer|queue|export))?$/.exec(url.pathname);
      if(match){
        const id=sessionName(match[1]),action=match[2];
        if(req.method==="GET"&&action==="messages")return send(res,200,await pi.transcript(id));
        if(req.method==="GET"&&action==="export"){
          const saved=await pi.exportHtml(id);
          res.writeHead(200,{"content-type":"text/html; charset=utf-8",
            "content-disposition":'attachment; filename="'+saved.name+'"',
            "cache-control":"no-store","x-content-type-options":"nosniff",
            "content-security-policy":"sandbox"});
          return res.end(saved.content);
        }
        if(req.method==="GET"&&action==="model")return send(res,200,await pi.currentModel(id));
        if(req.method==="GET"&&action==="resources")return send(res,200,await pi.resources(id));
        if(req.method==="GET"&&action==="ui")return send(res,200,await pi.pendingUi(id));
        if(req.method==="GET"&&action==="queue")return send(res,200,await pi.queued(id));
        if(req.method==="POST"&&action==="queue"){
          const input=await readJson(req);
          return send(res,200,await pi.queueMessage(id,input?.text,input?.mode));
        }
        if(req.method==="DELETE"&&action==="queue")
          return send(res,200,await pi.clearQueued(id));
        if(req.method==="POST"&&action==="ui-answer"){
          const input=await readJson(req);
          return send(res,200,await pi.answerUi(id,input?.requestId,input?.answer));
        }

        if(req.method==="GET"&&action==="tree")return send(res,200,await pi.tree(id));
        if(req.method==="POST"&&action==="thinking"){
          const input=await readJson(req);
          if(typeof input?.level!=="string")throw new TypeError("level must be string");
          return send(res,200,await pi.setThinkingLevel(id,input.level));
        }
        if(req.method==="POST"&&action==="compact")return send(res,200,await pi.compactSession(id));
        if(req.method==="POST"&&action==="reload")return send(res,200,await pi.reloadSession(id));
        if(req.method==="POST"&&action==="navigate"){
          const input=await readJson(req);
          if(typeof input?.entryId!=="string")throw new TypeError("entryId must be string");
          return send(res,200,await pi.navigateSession(id,input.entryId));
        }
        if(req.method==="POST"&&action==="messages"){
          const input=await readJson(req);
          if(input?.checks!==undefined&&(!Array.isArray(input.checks)||input.checks.length>16||input.checks.length<1))
            throw Object.assign(new Error("Invalid artifact acceptance checks"),{status:400});
          const result=await pi.send(id,requestText(input?.text));
          if(input?.checks!==undefined){
            const verification=await verifyArtifacts(config.workspace,input.checks);
            return send(res,verification.passed?200:422,{
              ...result,verification,...(verification.passed?{}:{error:"Artifact acceptance checks failed"})
            });
          }
          return send(res,result.status==="error"?422:200,result);
        }
        if(req.method==="POST"&&action==="abort")return send(res,200,await pi.abort(id));
        if(req.method==="POST"&&action==="model"){
          const input=await readJson(req);
          if(typeof input?.provider!=="string"||typeof input?.model!=="string")
            throw new TypeError("provider and model required");
          return send(res,200,await pi.selectModel(id,input.provider,input.model));
        }
        if(req.method==="GET"&&action==="events"){
          const stop=await pi.watch(id,event=>{
            if(!res.destroyed)res.write("event: pi\ndata: "+JSON.stringify(event)+"\n\n");
          });
          res.writeHead(200,{"content-type":"text/event-stream","cache-control":"no-cache",
            "connection":"keep-alive","x-content-type-options":"nosniff"});
          res.write(": connected\n\n");
          res.once("close",()=>stop());
          return;
        }
      }
      if(req.method==="GET"&&!url.pathname.startsWith("/api/"))return staticFile(url,res,config.sharedUi?sharedRoot:defaultRoot);
      return send(res,404,{error:"Not found"});
    }catch(error){
      const code=error?.status??(error instanceof TypeError?400:500);
      if(code>=500)console.error("Pi SDK transport error",error);
      if(!res.headersSent)send(res,code,{error:code>=500?"Pi runtime failed; inspect local logs":error.message});
      else res.end();
    }
  });
}
