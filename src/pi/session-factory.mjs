import { join } from "node:path";
import { bundledPiFeatures } from "./package-features.mjs";
import {
  createAgentSession, SessionManager, DefaultResourceLoader, getAgentDir,
  SettingsManager, createCodemodeExtension, createToolSearchExtension,
  createMcpExtension
} from "@earendil-works/pi-coding-agent";

// Pi owns all agents, tools, cache/compaction and native JSONL persistence.
// DOMINION only supplies the working directory and UI adapter.
export async function openStockPiSession(config,id,modelRuntime,{createSession=createAgentSession}={}){
  const settingsManager=SettingsManager.create(config.workspace);
  if(config.enableActions){
    settingsManager.applyOverrides({defaultTools:["+codemode","+tool_search"]});
  }
  const extras=bundledPiFeatures();
  // Plan Mode & Subagent are unmodified official Pi example source files,
  // shipped by @earendil-works/pi-coding-agent@1.7.0 itself.
  // Subagents spawn their own Pi subprocess and must not bypass read-only mode.
  const optionalExtensions=config.enableActions?extras.extensions:extras.extensions.slice(1);
  const resourceLoader=new DefaultResourceLoader({
    cwd:config.workspace,
    agentDir:getAgentDir(),
    settingsManager,
    additionalExtensionPaths:optionalExtensions,
    // Native Pi already discovers .pi/prompts in the active workspace.
    // These project prompts add agentScope: "project" to upstream workflows.
    extensionFactories:[
      createCodemodeExtension({mode:"on"}),
      createToolSearchExtension(),
      createMcpExtension()
    ]
  });
  await resourceLoader.reload();
  const sessionManager=SessionManager.open(
    join(config.sessionDir,id+".jsonl"),config.sessionDir,config.workspace);
  const {session}=await createSession({
    cwd:config.workspace,modelRuntime,sessionManager,settingsManager,resourceLoader,
    ...(config.enableActions?{}:{tools:["read","ls","find","grep","codemode","tool_search"]})
  });
  try{
    await session.bindExtensions({});
    return {session,resourceLoader};
  }catch(error){
    session.dispose();
    throw error;
  }
}
