import { ModelRuntime } from "@earendil-works/pi-coding-agent";
import {saveLocalPiModel} from "./pi/local-model.mjs";
import {mkdir,readFile} from "node:fs/promises";
import {join,resolve} from "node:path";
import {openMemoryStore} from "./memory/store.mjs";
import { requestText } from "./config.mjs";
import { createSessionStore } from "./pi/session-store.mjs";
import {requireIdle,thinkingLevels,setThinking,compact,reload,sessionTree,navigate} from "./pi/session-controls.mjs";
import { contentText,projectMessages } from "./pi/presentation.mjs";

// The bridge exposes existing Pi capabilities; it is NOT a second agent harness.
export function createPiBridge(config,{factory,createModels=()=>ModelRuntime.create()}={}){
  let modelsPromise;
  const models=()=>modelsPromise??=createModels();
  let memoryStore;
  const memory=()=>memoryStore??=openMemoryStore(resolve(config.sessionDir,"..","memory.sqlite"));
  const sessionFactory=factory??(async(cfg,id,runtime)=>{
    const {openStockPiSession}=await import("./pi/session-factory.mjs");
    return openStockPiSession(cfg,id,runtime,{memoryStore:memory()});
  });
  const store=createSessionStore(config,{factory:sessionFactory,models});
  const open=store.open;

  async function send(id,raw){
    const text=requestText(raw);
    const state=await open(id);
    if(state.working||!state.session.isIdle)
      throw Object.assign(new Error("Pi session busy; wait or stop first"),{status:409});
    state.working=true;
    try{
      const before=state.session.messages.length;
      await state.session.prompt(text);
      // Stock Pi extension commands (/plan, /todos, custom prompts)
      // can be handled without a model turn. Never return an older answer.
      if(state.session.messages.length===before){
        return {status:"command_handled",answer:"",
          messages:projectMessages(state.session.messages),stats:state.session.getSessionStats()};
      }
      const last=state.session.messages.filter(m=>m.role==="assistant").at(-1);
      const stopReason=last?.stopReason;
      return {
        status:stopReason==="error"?"error":stopReason==="aborted"?"aborted":"completed",
        answer:contentText(last?.content),
        messages:projectMessages(state.session.messages),
        stats:state.session.getSessionStats()
      };
    }finally{state.working=false;}
  }
  async function transcript(id){
    const state=await open(id);
    return {session:id,messages:projectMessages(state.session.messages),
      running:state.working||!state.session.isIdle,stats:state.session.getSessionStats()};
  }
  async function abort(id){
    const state=await open(id);
    await state.session.abort();
    return {status:"aborted",session:id};
  }
  async function currentModel(id){
    const state=await open(id);
    return {provider:state.session.model?.provider??null,model:state.session.model?.id??null,
      thinking:state.session.thinkingLevel,thinkingLevels:thinkingLevels(state),tools:state.session.getActiveToolNames(),
      cwd:config.workspace,actionsEnabled:config.enableActions};
  }
  async function availableModels(){
    return (await(await models()).getAvailable()).map(m=>({
      provider:m.provider,id:m.id,name:m.name??m.id
    }));
  }
  async function configureLocalModel(input){return saveLocalPiModel(input,await models());}
  async function configureRuntimeKey(provider,key){
    if(typeof provider!=="string"||!/^[a-zA-Z0-9][a-zA-Z0-9_-]{0,79}$/.test(provider))
      throw Object.assign(new Error("Invalid Pi provider ID"),{status:400});
    if(typeof key!=="string"||key.length<1||key.length>8192)
      throw Object.assign(new Error("Invalid API key length"),{status:400});
    await(await models()).setRuntimeApiKey(provider,key);
    return {provider,registered:true,scope:"memory"};
  }
  async function removeRuntimeKey(provider){
    if(typeof provider!=="string"||!/^[a-zA-Z0-9][a-zA-Z0-9_-]{0,79}$/.test(provider))
      throw Object.assign(new Error("Invalid Pi provider ID"),{status:400});
    await(await models()).removeRuntimeApiKey(provider);
    return {provider,registered:false,scope:"memory"};
  }
  async function selectModel(id,provider,modelId){
    const state=await open(id);
    if(state.working||!state.session.isIdle)
      throw Object.assign(new Error("Pi session busy"),{status:409});
    const model=(await models()).getModel(provider,modelId);
    if(!model)throw new TypeError("Model not registered in stock Pi");
    await state.session.setModel(model);
    return currentModel(id);
  }
  async function resources(id){
    const state=await open(id);
    // Return metadata from Pi's actual ResourceLoader; do not construct a
    // pretend Skills/MCP registry or duplicate prompt content in DOMINION.
    const skills=state.resourceLoader.getSkills();
    const prompts=state.resourceLoader.getPrompts();
    const extensions=state.resourceLoader.getExtensions();
    return {
      activeTools:state.session.getActiveToolNames(),
      tools:state.session.getAllTools().map(tool=>({
        name:tool.name,description:tool.description,exposure:tool.exposure
      })),
      skills:skills.skills.map(skill=>({
        name:skill.name,description:skill.description,location:skill.filePath??skill.path??null
      })),
      prompts:prompts.prompts.map(template=>({name:template.name,description:template.description})),
      extensions:extensions.extensions.map(extension=>({
        path:extension.path,
        tools:[...extension.tools.keys()],
        commands:[...extension.commands.keys()]
      })),
      contextFiles:state.resourceLoader.getAgentsFiles().agentsFiles.map(file=>file.path),
      diagnostics:[...skills.diagnostics,...prompts.diagnostics,...extensions.errors.map(error=>({message:error.error,source:error.path}))].map(diagnostic=>({
        message:diagnostic.message??String(diagnostic),source:diagnostic.source??null
      }))
    };
  }
  // The official Pi SDK already owns steering and follow-up queues.
  // Keep DOMINION as an HTTP adapter, not a second task scheduler.
  // Owner-verified product memory is independent of Pi's JSONL sessions.
  // Retrieval is injected only through the official Pi extension lifecycle.
  function memoryList(limit=100){return memory().list(limit);}
  function memorySearch(query,limit=8){return memory().search(query,{limit});}
  function memoryRemember(input){return memory().add(input);}
  function memoryEdit(id,input){return memory().update(id,input);}
  function memoryForget(id){return memory().remove(id);}
  function memoryRevisions(id){return memory().revisions(id);}
  async function close(){
    try{await store.close();}
    finally{memoryStore?.close();memoryStore=undefined;}
  }
  async function exportHtml(id){
    const state=await open(id);
    if(state.working||!state.session.isIdle)
      throw Object.assign(new Error("Wait until Pi finishes the current task to export"),{status:409});
    const exportsDir=join(config.sessionDir,"exports");
    await mkdir(exportsDir,{recursive:true});
    const filepath=join(exportsDir,id+".html");
    await state.session.exportToHtml(filepath);
    return {name:"dominion-"+id+".html",content:await readFile(filepath)};
  }
  async function queued(id){
    const state=await open(id);
    const steering=[...state.session.getSteeringMessages()];
    const followUp=[...state.session.getFollowUpMessages()];
    return {steering,followUp,count:state.session.pendingMessageCount};
  }
  async function queueMessage(id,raw,mode){
    const text=requestText(raw);
    if(mode!=="steer"&&mode!=="followUp")
      throw Object.assign(new Error("Unsupported stock Pi queue mode"),{status:400});
    const state=await open(id);
    if(!state.working||state.session.isIdle)
      throw Object.assign(new Error("A Pi task must be running to queue a new instruction"),{status:409});
    const disposition=mode==="steer"
      ?await state.session.steer(text):await state.session.followUp(text);
    return {mode,disposition,...await queued(id)};
  }
  async function clearQueued(id){
    const state=await open(id);
    const cleared=state.session.clearQueue();
    return {cleared,...await queued(id)};
  }
  async function pendingUi(id){
    const state=await open(id);
    return {requests:state.uiBridge?.snapshot()??[],
      statuses:state.uiBridge?.status()??{},widgets:state.uiBridge?.widgets()??{}};
  }
  async function answerUi(id,requestId,answer){
    if(typeof requestId!=="string"||requestId.length>100)
      throw Object.assign(new Error("Invalid UI request ID"),{status:400});
    const state=await open(id);
    const accepted=state.uiBridge?.resolveRequest(requestId,answer);
    if(!accepted)throw Object.assign(new Error("UI request expired or answer rejected"),{status:409});
    return {accepted:true};
  }
  async function setThinkingLevel(id,level){return setThinking(await open(id),level);}
  async function compactSession(id){return compact(await open(id));}
  async function reloadSession(id){return reload(await open(id));}
  async function tree(id){return sessionTree(await open(id));}
  async function navigateSession(id,entryId){return navigate(await open(id),entryId);}
  async function watch(id,notify){
    const state=await open(id);
    state.listeners.add(notify);
    return ()=>state.listeners.delete(notify);
  }
  return {send,transcript,list:store.list,abort,currentModel,availableModels,
    selectModel,configureLocalModel,configureRuntimeKey,removeRuntimeKey,setThinkingLevel,compactSession,reloadSession,tree,navigateSession,
    resources,exportHtml,memoryList,memorySearch,memoryRemember,memoryEdit,memoryForget,memoryRevisions,
    queued,queueMessage,clearQueued,pendingUi,answerUi,watch,close};
}
