import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { requestText, requestKey, sessionName } from "./config.mjs";

const base=dirname(fileURLToPath(import.meta.url));
const web=join(base,"..","web");

function send(res,status,data,contentType="application/json; charset=utf-8"){
  res.writeHead(status,{"content-type":contentType,"cache-control":"no-store",
    "x-content-type-options":"nosniff","referrer-policy":"no-referrer",
    "content-security-policy":"default-src 'self'; connect-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; base-uri 'none'; object-src 'none'"});
  res.end(contentType.startsWith("application/json")?JSON.stringify(data):data);
}
async function bodyJson(req){
  if(!String(req.headers["content-type"]??"").startsWith("application/json")){
    throw Object.assign(new Error("JSON content-type required"),{status:415});
  }
  const bytes=[];
  let size=0;
  for await(const chunk of req){
    size+=chunk.length;
    if(size>70_000)throw Object.assign(new Error("Request too large"),{status:413});
    bytes.push(chunk);
  }
  try{return JSON.parse(Buffer.concat(bytes).toString("utf8"));}
  catch{throw Object.assign(new Error("Malformed JSON"),{status:400});}
}
export function makeHttpServer(engine){
  return createServer(async(req,res)=>{
    try{
      const url=new URL(req.url??"/","http://127.0.0.1");
      const path=url.pathname;
      // Binding to loopback is not enough against DNS rebinding. Reject
      // foreign Host headers before any privileged API or Pi file tool.
      const hostName=new URL("http://"+(req.headers.host??"invalid")).hostname;
      if(!["127.0.0.1","localhost","[::1]"].includes(hostName.toLowerCase())){
        return send(res,403,{error:"Localhost Host header required"});
      }
      const sameOrigin=req.headers.origin;
      if(sameOrigin){
        const originUrl=new URL(sameOrigin);
        const host=(req.headers.host??"").toLowerCase();
        if(originUrl.host.toLowerCase()!==host||originUrl.protocol!=="http:"){
          return send(res,403,{error:"Cross-origin requests disabled"});
        }
      }
      if(req.method==="GET"&&(path==="/"||path==="/index.html")){
        return send(res,200,await readFile(join(web,"index.html"),"utf8"),"text/html; charset=utf-8");
      }
      if(req.method==="GET"&&path==="/app.js"){
        return send(res,200,await readFile(join(web,"app.js"),"utf8"),"text/javascript; charset=utf-8");
      }
      if(req.method==="GET"&&path==="/style.css"){
        return send(res,200,await readFile(join(web,"style.css"),"utf8"),"text/css; charset=utf-8");
      }
      if(req.method==="GET"&&path==="/api/health"){
        return send(res,200,{status:"ready",runtime:"pi-durable-1.7.0",...engine.model()});
      }
      if(req.method==="GET"&&path==="/api/sessions"){
        return send(res,200,{sessions:await engine.list()});
      }
      if(req.method==="GET"&&path==="/api/approvals"){
        return send(res,200,{pending:engine.approvals()});
      }
      const approval=/^\/api\/approvals\/([a-f0-9-]{36})$/.exec(path);
      if(req.method==="POST"&&approval){
        const decision=await bodyJson(req);
        if(typeof decision?.allow!=="boolean"){
          return send(res,400,{error:"allow must be boolean"});
        }
        return engine.decideApproval(approval[1],decision.allow)?
          send(res,200,{ok:true}):
          send(res,404,{error:"Approval expired or not found"});
      }
      const match=/^\/api\/sessions\/([^/]+)(?:\/(messages|usage|events|memories|abort))?$/.exec(path);
      if(match){
        const id=sessionName(match[1]);
        const suffix=match[2]??"";
        if(req.method==="GET"&&suffix==="messages")return send(res,200,await engine.transcript(id));
        if(req.method==="GET"&&suffix==="usage")return send(res,200,await engine.usage(id));
        if(req.method==="GET"&&suffix==="memories")return send(res,200,{items:await engine.memories(id,url.searchParams.get("q")??"")});
        if(req.method==="POST"&&suffix==="abort")return send(res,200,await engine.abort(id));
        if(req.method==="POST"&&suffix==="messages"){
          const payload=await bodyJson(req);
          if(!payload||Array.isArray(payload)||typeof payload!=="object")throw new TypeError("JSON object required");
          const result=await engine.send(id,requestText(payload.text),requestKey(payload.requestId),payload.checks);
          return send(res,result.status==="completed"?200:
            result.status==="verification_failed"?422:409,result);
        }
        if(req.method==="GET"&&suffix==="events"){
          res.writeHead(200,{"content-type":"text/event-stream","cache-control":"no-cache",
            "connection":"keep-alive","x-content-type-options":"nosniff"});
          const emit=data=>{
            if(!res.destroyed)res.write("event: state\ndata: "+JSON.stringify(data)+"\n\n");
          };
          const stop=await engine.watch(id,emit);
          // IncomingMessage.close fires after the GET request is read; use the
          // response lifetime so the Pi watch survives until the client leaves.
          res.once("close",()=>void stop());
          return;
        }
      }
      return send(res,404,{error:"Not found"});
    }catch(error){
      const status=error?.status??(error instanceof TypeError?400:500);
      const detail=status>=500?"Pi backend failed; see local server logs":error.message;
      if(status>=500)console.error("Pi request error",error);
      if(!res.headersSent)send(res,status,{error:detail});
      else res.end();
    }
  });
}
