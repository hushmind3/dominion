import { mkdir,readdir } from "node:fs/promises";
import { join } from "node:path";
import { createAgentSession,SessionManager,ModelRuntime,DefaultResourceLoader,
  getAgentDir,SettingsManager,createCodemodeExtension,createToolSearchExtension,
  createMcpExtension } from "@earendil-works/pi-coding-agent";
import { sessionName,requestText } from "./config.mjs";

const contentText=content=>typeof content==="string"?content:
  Array.isArray(content)?content.filter(part=>part.type==="text").map(part=>part.text??"").join(""):"";
function projection(messages){
  return messages.filter(m=>["user","assistant","toolResult"].includes(m.role)).map((m,i)=>({
    id:i,role:m.role==="toolResult"?"tool":m.role,text:contentText(m.content),
    tool:m.toolName??null,error:m.isError??false,stopReason:m.stopReason??null,
    calls:m.role==="assistant"?(m.content??[]).filter(c=>c.type==="toolCall")
      .map(c=>({id:c.id,name:c.name,arguments:c.arguments})):[]
  }));
}
// Transport ONLY. Official Pi AgentSession owns planning, tools, compaction,
// session JSONL, model context, built-in extension discovery and skills.
export function createPiBridge(config,{createSession=createAgentSession,createModels=()=>ModelRuntime.create()}={}){
  const sessions=new Map(),opening=new Map();let closed=false,modelPromise;
  const models=()=>modelPromise??=createModels();
  async function open(id){
    sessionName(id);
    if(closed)throw Error("Pi bridge is closing");
    if(sessions.has(id))return sessions.get(id);
    if(opening.has(id))return opening.get(id);
    const task=(async()=>{
      await mkdir(config.sessionDir,{recursive:true});
      const modelRuntime=await models();
      const manager=SessionManager.open(join(config.sessionDir,id+".jsonl"),config.sessionDir,config.workspace);
      // Official Pi SDK integration: all 3 extensions are Pi's own published
      // factories; no DOMINION tool registry, agent loop or MCP protocol wrapper.
      const settingsManager=SettingsManager.create(config.workspace);
      if(config.enableActions){
        settingsManager.applyOverrides({defaultTools:["+codemode","+tool_search"]});
      }
      const resourceLoader=new DefaultResourceLoader({
        cwd:config.workspace,agentDir:getAgentDir(),
        settingsManager,extensionFactories:[
          createCodemodeExtension({mode:"on"}),
          createToolSearchExtension(),
          createMcpExtension()
        ]
      });
      await resourceLoader.reload();
      const {session}=await createSession({
        cwd:config.workspace,modelRuntime,sessionManager:manager,
        settingsManager,resourceLoader,
        ...(config.enableActions?{}:{tools:["read","ls","find","grep"]})
      });
      const clients=new Set();
      const unsubscribe=session.subscribe(event=>{
        const data={type:event.type,session:id};
        if(event.type==="message_update"&&event.assistantMessageEvent?.type==="text_delta")
          data.delta=event.assistantMessageEvent.delta;
        if(event.type==="tool_execution_start"||event.type==="tool_execution_end"){
          data.tool=event.toolName;data.toolCallId=event.toolCallId;
          if(event.type==="tool_execution_end")data.isError=event.isError;
        }
        for(const notify of clients)notify(data);
      });
      try{await session.bindExtensions({});}
      catch(e){unsubscribe();session.dispose();throw e;}
      const state={id,session,clients,unsubscribe,working:false};
      sessions.set(id,state);return state;
    })();
    opening.set(id,task);try{return await task;}finally{opening.delete(id);}
  }
  async function send(id,text){
    const state=await open(id);text=requestText(text);
    if(state.working||!state.session.isIdle)
      throw Object.assign(new Error("Pi session busy; wait or stop first"),{status:409});
    state.working=true;
    try{
      await state.session.prompt(text);
      const last=state.session.messages.filter(m=>m.role==="assistant").at(-1);
      return {status:last?.stopReason==="error"?"error":"completed",answer:contentText(last?.content),
        messages:projection(state.session.messages),stats:state.session.getSessionStats()};
    }finally{state.working=false;}
  }
  async function transcript(id){
    const state=await open(id);
    return {session:id,messages:projection(state.session.messages),
      running:state.working||!state.session.isIdle,stats:state.session.getSessionStats()};
  }
  async function list(){
    const names=await readdir(config.sessionDir).catch(e=>{if(e.code==="ENOENT")return [];throw e;});
    return [...new Set([...sessions.keys(),...names.filter(n=>/^[a-zA-Z0-9_-]{1,64}\.jsonl$/.test(n))
      .map(n=>n.slice(0,-6))])];
  }
  async function abort(id){const state=await open(id);await state.session.abort();return {status:"aborted",session:id};}
  async function currentModel(id){
    const state=await open(id);
    return {provider:state.session.model?.provider??null,model:state.session.model?.id??null,
      thinking:state.session.thinkingLevel,tools:state.session.getActiveToolNames(),
      cwd:config.workspace,actionsEnabled:config.enableActions};
  }
  async function availableModels(){
    return (await (await models()).getAvailable()).map(m=>({provider:m.provider,id:m.id,name:m.name??m.id}));
  }
  async function selectModel(id,provider,modelId){
    const state=await open(id);
    if(state.working||!state.session.isIdle)throw Object.assign(new Error("Pi session busy"),{status:409});
    const model=(await models()).getModel(provider,modelId);
    if(!model)throw new TypeError("Model not registered in stock Pi");
    await state.session.setModel(model);return currentModel(id);
  }
  async function watch(id,listener){const state=await open(id);state.clients.add(listener);return ()=>state.clients.delete(listener);}
  async function close(){
    closed=true;
    await Promise.allSettled([...sessions.values()].map(async state=>{
      await state.session.abort();state.unsubscribe();state.session.dispose();
    }));
    sessions.clear();
  }
  return {send,transcript,list,abort,currentModel,availableModels,selectModel,watch,close};
}
