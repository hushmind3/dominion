import { randomUUID } from "node:crypto";
import { mkdir, readdir } from "node:fs/promises";
import { join } from "node:path";
import { BACKGROUND_CONTEXT as ctx } from "@earendil-works/chord/context";
import {
  AssistantEntry, Harness, UsageDoc, ToolTask, createRegistry, defineExtension, hook
} from "@earendil-works/pi-durable";
import { openNodeSqliteStorage } from "@earendil-works/pi-durable/storage/sqlite/node";
import { NodeExecutionEnv } from "@earendil-works/pi-durable/env/node";
import { CodingTools, createReadTool } from "@earendil-works/pi-durable/tools";
import { createToolSearchExtension } from "@earendil-works/pi-durable/tool-search";
import { CodemodeSandbox } from "@earendil-works/pi-codemode";
import { createCodemodeExtension } from "@earendil-works/pi-durable/codemode";
import { sessionName, requestText, requestKey } from "./config.mjs";
import { setupModels } from "./models.mjs";
import { createApprovalGate } from "./approval.mjs";
import { validateChecks, verifyChecks } from "./verification.mjs";
import { makeSubagentExtension } from "./subagent.mjs";
import { makeApprovalAudit } from "./audit.mjs";
import { makeBudgetExtension } from "./budget.mjs";
import { makeMemoryExtension, MemoryDoc } from "./memory.mjs";

function textParts(message){
  const content=message?.content;
  if(typeof content==="string")return content;
  if(!Array.isArray(content))return "";
  return content.filter(x=>x.type==="text").map(x=>x.text??"").join("");
}
function normalizeEntry(entry){
  const messages=Array.isArray(entry?.model)?entry.model:[];
  return {id:entry.id,kind:entry.kind,
    messages:messages.filter(x=>["assistant","user","toolResult"].includes(x.role)).map(x=>({
      role:x.role==="toolResult"?"tool":x.role,
      content:textParts(x).slice(0,8000),
      ...(x.role==="toolResult"?{tool:x.toolName??"",isError:x.isError===true}:{})
    }))};
}

// One in-process Pi Durable Harness per session. No Rust host, old algorithm,
// background worker wrapper, or process-spawning model bridge.
export function createPiEngine(config,{models=setupModels(config)}={}){
  const open=new Map();
  const opening=new Map();
  const audit=makeApprovalAudit(config.dataDir);
  const sandbox=new CodemodeSandbox({memoryLimitBytes:256*1024*1024});
  // A registry belongs to exactly one Pi SQLite session. Every owned child
  // conversation uses that session's gate, including after a cold restart.
  // Approval is never inferred from a child conversation's name or model text.
  function installRegistry(approvalGate) {
    const registry=createRegistry();
    if(config.enableActions)registry.install(CodingTools);
    else registry.install(defineExtension({name:"read-only",tools:[createReadTool()]}));
    registry.install(createToolSearchExtension());
    registry.install(createCodemodeExtension({sandbox,models:false}));
    registry.install(makeSubagentExtension());
    registry.install(makeMemoryExtension());
    registry.install(makeBudgetExtension(config.maxConversationTokens));
    registry.install(defineExtension({name:"owner-tool-approval",hooks:[
      hook(ToolTask,{beforeTool:(call,api,context)=>approvalGate.request(call,api,context)})
    ]}));
    return registry;
  }
  const agent={model:{provider:config.provider,modelId:config.model},
    cwd:config.workspace,thinkingLevel:"off",maxTurns:24,
    instructions:"You are DOMINION, a Pi-native agent. Use only actual tool observations. Never claim that an unexecuted action succeeded. Follow the owner's latest message.",
    // Default Pi reserve/retention is tuned for larger context windows. Our
    // default local Ollama model advertises 32K context; keep the recent span
    // smaller than the trigger threshold to avoid ineffective compactions.
    compaction:{enabled:true,reserveTokens:4096,keepRecentTokens:8192,backgroundTokens:2048}};

  async function session(id){
    id=sessionName(id);
    if(open.has(id))return open.get(id);
    if(opening.has(id))return opening.get(id);
    const task=(async()=>{
      await mkdir(join(config.dataDir,"sessions"),{recursive:true});
      await mkdir(config.workspace,{recursive:true});
      const file=join(config.dataDir,"sessions",id+".sqlite");
      const approvalGate=createApprovalGate({sessionFor:()=>id,onDecision:audit});
      const registry=installRegistry(approvalGate);
      const harness=await Harness.open(await openNodeSqliteStorage(file),{
        models,registry,
        env:({cwd})=>new NodeExecutionEnv({cwd:cwd??config.workspace}),
        settings:{retry:{enabled:false,maxRetries:0},stream:{timeoutMs:120000,maxRetries:0}}
      },ctx);
      const root=await harness.root(ctx,{agent});
      const state={id,harness,root,approvalGate,inflight:new Map(),completed:new Map()};
      open.set(id,state);
      // Resume native Pi tasks that were pending in its durable scheduler.
      // Pi itself owns retry decisions, tool replay flags and context.
      harness.resume();
      return state;
    })();
    opening.set(id,task);
    try{return await task;}finally{opening.delete(id);}
  }
  async function send(id,raw,requestId,rawChecks){
    const text=requestText(raw);
    const checks=validateChecks(rawChecks);
    const key=requestKey(requestId)??randomUUID();
    const signature=JSON.stringify({text,checks});
    const current=await session(id);
    const cached=current.completed.get(key);
    if(cached){
      if(cached.signature!==signature)throw new TypeError("requestId already belongs to different input or checks");
      return cached.result;
    }
    const live=current.inflight.get(key);
    if(live){
      if(live.signature!==signature)throw new TypeError("requestId already belongs to different running input or checks");
      return live.promise;
    }
    const task=(async()=>{
      // Pi persists the submission and all model/tool tasks. No alternate loop.
      const submission=await current.root.submit({
        type:"input",content:text,requestId:key,whenBusy:"reject"
      },ctx);
      const settled=await submission.wait(ctx);
      if(settled.status!=="done"||settled.type!=="input"){
        return {requestId:key,submissionId:submission.id,status:"needs_review",
          reason:settled.reason??"Pi submission did not settle"};
      }
      const entry=await current.root.commit(tx=>tx.entry(AssistantEntry,settled.answer),ctx);
      const answer=entry?.model?.map(textParts).join("\n")??"";
      // A model saying "done" does not prove it wrote the requested file.
      // Verify the actual workspace after Pi settles its own tool tasks.
      const verified=answer?await verifyChecks(config.workspace,checks):{verified:null,checks:[]};
      const response={requestId:key,submissionId:submission.id,
        status:!answer?"needs_review":verified.verified===false?"verification_failed":"completed",
        answer,verified:verified.verified,checkResults:verified.checks};
      current.completed.set(key,{signature,result:response});
      return response;
    })();
    current.inflight.set(key,{signature,promise:task});
    try{return await task;}finally{current.inflight.delete(key);}
  }
  async function transcript(id){
    const current=await session(id);
    const page=await current.root.entries({},60,undefined,ctx);
    return {session:id,items:page.items.map(normalizeEntry),hasEarlier:!!page.before};
  }
  async function memories(id,query){
    const current=await session(id);
    const snapshot=await current.harness.snapshot(MemoryDoc,ctx);
    const items=snapshot?.items??[];
    if(typeof query==="string"&&query.trim()){
      const {retrieveMemories}=await import("./memory.mjs");
      return retrieveMemories(items,query,20);
    }
    return items.slice(-100);
  }
  async function usage(id){
    const current=await session(id);
    return (await current.harness.snapshot(UsageDoc,current.root.id,ctx))??null;
  }
  async function list(){
    const dir=join(config.dataDir,"sessions");
    const names=await readdir(dir).catch(error=>{
      if(error?.code==="ENOENT")return [];throw error;
    });
    return names.filter(name=>name.endsWith(".sqlite"))
      .map(name=>name.slice(0,-7)).filter(name=>/^[a-zA-Z0-9_-]{1,64}$/.test(name));
  }
  async function abort(id){
    const current=await session(id);
    // Pi cancels the complete native task ownership tree, including any
    // in-flight subagents and the ToolTask approval hook. Never replay the
    // possibly side-effecting command as a new request.
    await current.root.abort(ctx);
    return {status:"aborted",session:id};
  }
  async function watch(id,onChange){
    const current=await session(id);
    const watcher=await current.root.watch(ctx);
    onChange(watcher.value);
    watcher.start(call=>{if(call.kind==="value")onChange(call.value);});
    return ()=>watcher.stop();
  }
  async function close(){
    for(const entry of open.values())entry.approvalGate.close();
    for(const entry of open.values())await entry.harness.close(ctx);
    open.clear();
    await sandbox.close?.();
  }
  return {send,abort,transcript,usage,memories,list,watch,close,
    approvals:()=>[...open.values()].flatMap(entry=>entry.approvalGate.list()),
    decideApproval:(approvalId,allow)=>{
      for(const entry of open.values())if(entry.approvalGate.decide(approvalId,allow))return true;
      return false;
    },
    model:()=>({
    provider:config.provider,model:config.model,mode:config.enableActions?"coding":"read-only"
  })};
}
