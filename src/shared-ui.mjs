import {randomUUID} from "node:crypto";
import {sessionName,requestText} from "./config.mjs";

// UI protocol adapter only. Pi remains the single execution and persistence owner.
export function makeSharedUiRoutes(pi,config,{send,readJson}) {
  const running=new Set(), subscribers=new Set(), modelBySession=new Map(), titles=new Map();
  const publish=event=>{for(const res of subscribers)if(!res.destroyed)res.write("data: "+JSON.stringify(event)+"\n\n");};
  const record=(kind,id)=>publish({type:"record",kind,record:{id,sessionId:id}});
  const sessionRow=id=>({id,title:titles.get(id)||id,agentId:"pi",conversationMode:"agent",...modelBySession.get(id)});
  const rememberModel=(id,m)=>{if(m?.provider&&m?.model)modelBySession.set(id,{providerId:m.provider,model:m.model});};
  const messages=(id,rows)=>rows.map(m=>({id:id+"-"+m.id,session_id:id,role:m.role,content:m.text??"",
    agent_id:m.role==="assistant"?"pi":undefined,
    tool_calls:m.calls?.map(c=>({id:c.id,type:"function",function:{name:c.name,arguments:JSON.stringify(c.arguments??{})}})),
    metadata:m.tool?{toolName:m.tool,error:m.error}:undefined}));
  const listProviders=async()=>{const groups=new Map();for(const m of await pi.availableModels()){
    if(!groups.has(m.provider))groups.set(m.provider,{id:m.provider,name:m.provider,kind:"pi",enabled:true,baseUrl:"",model:m.id});
  }return [...groups.values()];};
  const approvals=async()=>{const rows=[];for(const id of running){for(const q of (await pi.pendingUi(id)).requests){
    if(q.kind==="confirm")rows.push({id:q.requestId,tool:q.title,args:q.message,status:"pending",sessionId:id});
  }}return rows;};
  const fail=(res,message,status=501)=>send(res,status,{error:message});
  return async function shared(req,res,url){
    const path=url.pathname.slice("/api/shared".length),method=req.method;
    if(path==="/health"&&method==="GET")return send(res,200,{status:"ready",runtime:"pi-coding-agent",branch:"branch3",commit:""});
    if(path==="/status"&&method==="GET")return send(res,200,{agents:1,providers:(await listProviders()).length,jobs:running.size,executions:running.size});
    if(path==="/events"&&method==="GET"){
      res.writeHead(200,{"content-type":"text/event-stream","cache-control":"no-cache","connection":"keep-alive"});
      res.write(": connected\n\n");subscribers.add(res);
      const heartbeat=setInterval(()=>{if(!res.destroyed)res.write(": heartbeat\n\n")},15000);
      res.once("close",()=>{clearInterval(heartbeat);subscribers.delete(res)});return;
    }
    if(path==="/providers"&&method==="GET")return send(res,200,await listProviders());
    if(path==="/agents"&&method==="GET")return send(res,200,[{id:"pi",name:"Pi",description:"Stock Pi Coding Agent",systemPrompt:"",providerId:"",model:""}]);
    if(path==="/approvals"&&method==="GET")return send(res,200,await approvals());
    if(path==="/approvals"&&method==="POST"){
      const input=await readJson(req);
      if(typeof input?.allow!=="boolean")return fail(res,"Boolean approval required",400);
      const row=(await approvals()).find(x=>x.id===input.id);
      if(!row)return fail(res,"Pi approval expired",409);
      await pi.answerUi(row.sessionId,row.id,input.allow);return send(res,200,{resolved:true});
    }
    const provider=/^\/providers\/([^/]+)\/models$/.exec(path);
    if(provider&&method==="GET")return send(res,200,(await pi.availableModels()).filter(m=>m.provider===decodeURIComponent(provider[1])).map(({id,name})=>({id,name})));
    if(path==="/sessions"&&method==="GET")return send(res,200,(await pi.list()).map(sessionRow));
    if(path==="/sessions"&&method==="POST"){
      const input=await readJson(req),id=randomUUID();
      if(input?.agentId&&input.agentId!=="pi")return fail(res,"Only stock Pi is available",400);
      const m=input?.providerId&&input?.model?await pi.selectModel(id,input.providerId,input.model):await pi.currentModel(id);
      rememberModel(id,m);if(typeof input?.title==="string")titles.set(id,input.title.slice(0,100));
      record("session",id);return send(res,201,sessionRow(id));
    }
    const match=/^\/sessions\/([A-Za-z0-9_-]{1,64})\/(messages|usage|cancel|cancel-status|compact|resources|ui)$/.exec(path);
    if(match){const id=sessionName(match[1]),action=match[2];
      if(action==="messages"&&method==="GET"){
        const data=await pi.transcript(id);rememberModel(id,await pi.currentModel(id));
        return send(res,200,messages(id,data.messages));
      }
      if(action==="usage"&&method==="GET"){
        const stats=(await pi.transcript(id)).stats;
        if(typeof stats?.tokens?.total!=="number")return fail(res,"Pi token totals unavailable",503);
        return send(res,200,{totalTokens:stats.tokens.total});
      }
      if(action==="cancel"&&method==="POST"){await pi.abort(id);return send(res,200,{cancelled:true});}
      if(action==="cancel-status"&&method==="GET")return send(res,200,{stopped:!(await pi.transcript(id)).running});
      if(action==="resources"&&method==="GET")return send(res,200,await pi.resources(id));
      if(action==="ui"&&method==="GET")return send(res,200,await pi.pendingUi(id));
      if(action==="compact"&&method==="POST"){
        await pi.compactSession(id);record("message",id);
        // Branch2 expects counts; Pi does not expose a compatible count.
        return send(res,200,{status:"compacted"});
      }
    }
    if(path==="/chat"&&method==="POST"){
      const input=await readJson(req),id=sessionName(input.sessionId),prompt=requestText(input.input);
      if(running.has(id)||(await pi.transcript(id)).running||running.has(id))return fail(res,"Pi session already running",409);
      if(input.attachmentIds?.length||input.webSearch||input.autoLearning)return fail(res,"Attachment, web-search toggle and auto-learning are not mapped to Pi yet");
      if(input.agentId&&input.agentId!=="pi")return fail(res,"Only stock Pi is available",400);
      if(config.enableActions&&!(input.conversationMode==="agent"&&input.toolsExecutionEnabled))
        return fail(res,"Pi action mode is enabled on the server. Select Agent execution and enable tools, or restart Pi in read-only mode.",409);
      running.add(id);
      let stop;try{
        const current=await pi.currentModel(id);
        if(input.providerId&&input.model&&(current.provider!==input.providerId||current.model!==input.model))
          rememberModel(id,await pi.selectModel(id,input.providerId,input.model));
        else rememberModel(id,current);
        if(input.reasoningEffort&&input.reasoningEffort!=="auto"){
          const level=input.reasoningEffort==="none"?"off":input.reasoningEffort;
          await pi.setThinkingLevel(id,level);
        }else if(input.thinking===false&&current.thinkingLevels?.includes("off"))await pi.setThinkingLevel(id,"off");
        const emit=event=>{if(!res.destroyed&&!res.writableEnded)res.write("data: "+JSON.stringify(event)+"\n\n");};
        stop=await pi.watch(id,event=>{
          if(event.type==="message_update"&&event.delta)emit({type:"text",text:event.delta});
          if(event.type==="tool_execution_start")emit({type:"tool_start",name:event.tool});
          if(event.type==="tool_execution_end")emit(event.isError?{type:"tool_error",error:event.tool+" failed"}:{type:"tool_end",name:event.tool});
          if(event.type==="ui_request"&&event.kind==="confirm"){emit({type:"approval",id:event.requestId,tool:event.title,args:event.message});publish({type:"approval"});}
          if(event.type==="ui_closed")publish({type:"approval"});
        });
        res.writeHead(200,{"content-type":"text/event-stream","cache-control":"no-cache","connection":"keep-alive"});
        res.write(": connected\n\n");res.once("close",()=>stop?.());
        const result=await pi.send(id,prompt);
        if(result.status==="error")emit({type:"error",message:"Pi execution failed; see native transcript"});
        else if(result.status==="completed"){
          const last=result.messages?.filter(m=>m.role==="assistant").at(-1);
          if(last)emit({type:"assistant_saved",messageId:id+"-"+last.id});
        }
        emit({type:"done"});res.end();
      }catch(error){
        if(!res.headersSent)throw error;
        if(!res.destroyed&&!res.writableEnded){res.write("data: "+JSON.stringify({type:"error",message:"Pi execution failed; inspect local logs"})+"\n\n");res.end();}
      }finally{stop?.();running.delete(id);record("message",id);publish({type:"approval"});}
      return;
    }
    return fail(res,"This Branch2 UI route is not connected to the Pi backend yet: "+method+" "+path);
  };
}
