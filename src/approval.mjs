import { randomUUID } from "node:crypto";

// The official Pi ToolTask.beforeTool hook invokes this gate BEFORE recording
// its execution intent. Denials become native Pi tool error results. Approval
// state is ephemeral; a crashed process never auto-reuses a prior permission.
const MUTATIONS=new Set(["write","edit","bash","powershell","remember","forget_memory"]);
export function createApprovalGate({timeoutMs=120000,sessionFor=()=>null,onDecision=()=>{}}={}){
  const pending=new Map();
  let closed=false;
  function list(){
    return [...pending.values()].map(({id,session,tool,argumentsText,createdAt})=>
      ({id,session,tool,argumentsText,createdAt}));
  }
  function decide(id,allow){
    const item=pending.get(id);
    if(!item||typeof allow!=="boolean")return false;
    try{
      // A durable receipt must be written before Pi is released to execute.
      onDecision(item,allow);
    }catch(error){
      item.finish({block:"Owner approval audit failed; Pi tool not executed"});
      throw new Error("Approval not accepted: durable receipt unavailable",{cause:error});
    }
    item.finish(allow?undefined:{block:"Owner denied Pi tool execution"});
    return true;
  }
  function request(call,api,context){
    if(!MUTATIONS.has(call.name))return undefined;
    if(closed)return {block:"Owner approval service is closed"};
    const argumentsText=JSON.stringify(call.arguments??{});
    // Never ask for approval on a truncated, misleading command preview.
    if(argumentsText.length>32000)return {block:"Tool arguments too large for owner review"};
    const id=randomUUID();
    return new Promise(resolve=>{
      const session=sessionFor(api.conversationId);
      const item={id,session,tool:call.name,argumentsText,
        createdAt:new Date().toISOString(),finish};
      let timer;
      let completed=false;
      const onAbort=()=>finish({block:"Pi task was cancelled before approval"});
      function finish(result){
        if(completed)return;
        completed=true;
        clearTimeout(timer);
        context?.abortSignal?.removeEventListener?.("abort",onAbort);
        pending.delete(id);
        resolve(result);
      }
      if(context?.abortSignal?.aborted)return finish({block:"Pi task was cancelled"});
      pending.set(id,item);
      context?.abortSignal?.addEventListener?.("abort",onAbort,{once:true});
      timer=setTimeout(()=>finish({block:"Owner approval timed out"}),timeoutMs);
    });
  }
  function close(){
    closed=true;
    for(const item of [...pending.values()]){
      item.finish({block:"Pi host closed before owner approval"});
    }
  }
  return {request,list,decide,close};
}
