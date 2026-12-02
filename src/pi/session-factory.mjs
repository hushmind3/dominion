import { join } from "node:path";
import { bundledPiFeatures } from "./package-features.mjs";
import {configurePiCliForSubagents} from "./cli-invocation.mjs";
import {createPiUiBridge} from "./ui-bridge.mjs";
import {createDominionMemoryExtension} from "../memory/extension.mjs";
import {
  createAgentSession, SessionManager, DefaultResourceLoader, getAgentDir,
  SettingsManager, createCodemodeExtension, createToolSearchExtension,
  createMcpExtension
} from "@earendil-works/pi-coding-agent";

// Pi owns all agents, tools, cache/compaction and native JSONL persistence.
// DOMINION only supplies the working directory and UI adapter.
export async function openStockPiSession(config,id,modelRuntime,{createSession=createAgentSession,memoryStore=null}={}){
  const settingsManager=SettingsManager.create(config.workspace);
  if(config.enableActions){
    settingsManager.applyOverrides({defaultTools:["+codemode","+tool_search"]});
  }
  if(config.enableActions)configurePiCliForSubagents();
  const extras=config.enableActions?bundledPiFeatures():{extensions:[]};
  // Plan Mode & Subagent are unmodified official Pi example source files,
  // shipped by @earendil-works/pi-coding-agent@1.7.0 itself.
  // Subagents spawn their own Pi subprocess and must not bypass read-only mode.
  // The official Plan Mode example may expose additional bash tooling when
  // toggled. Do not load workflow extensions in strict read-only sessions.
  const optionalExtensions=config.enableActions?extras.extensions:[];
  const resourceLoader=new DefaultResourceLoader({
    cwd:config.workspace,
    agentDir:getAgentDir(),
    settingsManager,
    additionalExtensionPaths:optionalExtensions,
    // Native Pi already discovers .pi/prompts in the active workspace.
    // These project prompts add agentScope: "project" to upstream workflows.
    extensionFactories:config.enableActions?[
      createCodemodeExtension({mode:"on"}),
      createToolSearchExtension(),
      createMcpExtension(),
      ...(memoryStore?[createDominionMemoryExtension(memoryStore)]:[])
    ]:[
      createCodemodeExtension({mode:"on"}),
      createToolSearchExtension(),
      ...(memoryStore?[createDominionMemoryExtension(memoryStore)]:[])
    ]
  });
  await resourceLoader.reload();
  const sessionManager=SessionManager.open(
    join(config.sessionDir,id+".jsonl"),config.sessionDir,config.workspace);
  const {session}=await createSession({
    cwd:config.workspace,modelRuntime,sessionManager,settingsManager,resourceLoader,
    ...(config.enableActions?{}:{tools:["read","ls","find","grep","codemode","tool_search"]})
  });
  const uiBridge=createPiUiBridge();
  try{
    await session.bindExtensions({mode:"rpc",uiContext:uiBridge.ui});
    return {session,resourceLoader,uiBridge};
  }catch(error){
    uiBridge.close();
    session.dispose();
    throw error;
  }
}
