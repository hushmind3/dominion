import { join } from "node:path";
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
  const resourceLoader=new DefaultResourceLoader({
    cwd:config.workspace,
    agentDir:getAgentDir(),
    settingsManager,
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
