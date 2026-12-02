import { resolve } from "node:path";

const SESSION_PATTERN=/^[a-zA-Z0-9_-]{1,64}$/;

export function sessionName(value) {
  if(typeof value!=="string"||!SESSION_PATTERN.test(value)) {
    throw new TypeError("Session id must be 1-64 letters, digits, '_' or '-'");
  }
  return value;
}
export function requestText(value) {
  if(typeof value!=="string"||!value.trim()||value.length>64000) {
    throw new TypeError("Message must contain 1-64000 characters");
  }
  return value.trim();
}
export function requestKey(value) {
  if(value===undefined||value===null)return undefined;
  if(typeof value!=="string"||!SESSION_PATTERN.test(value)) {
    throw new TypeError("requestId must be 1-64 letters, digits, '_' or '-'");
  }
  return value;
}
export function readConfig(env=process.env,cwd=process.cwd()){
  const port=Number(env.DOMINION_PORT??4322);
  if(!Number.isInteger(port)||port<0||port>65535)throw new Error("Invalid DOMINION_PORT");
  const host=env.DOMINION_HOST??"127.0.0.1";
  // The UI and Pi file tools have local-owner authority. Do not expose them on a LAN.
  if(!["127.0.0.1","::1","localhost"].includes(host)){
    throw new Error("DOMINION_HOST must be loopback; remote binding is intentionally disabled");
  }
  const provider=env.DOMINION_PROVIDER??"ollama";
  if(!["ollama","openai","anthropic","openrouter"].includes(provider)){
    throw new Error("Unknown Pi provider");
  }
  const model=env.DOMINION_MODEL || (provider==="ollama"?"qwen3:8b":
    provider==="openai"?"gpt-4o-mini":
    provider==="anthropic"?"claude-sonnet-4-5":"openai/gpt-4o-mini");
  if(model.length>120)throw new Error("Invalid DOMINION_MODEL");
  const dataDir=resolve(cwd,env.DOMINION_DATA??".data");
  const workspace=resolve(cwd,env.DOMINION_WORKSPACE??".");
  const maxConversationTokens=Number(env.DOMINION_MAX_CONVERSATION_TOKENS??250000);
  if(!Number.isSafeInteger(maxConversationTokens)||maxConversationTokens<1||maxConversationTokens>10000000){
    throw new Error("Invalid DOMINION_MAX_CONVERSATION_TOKENS (1..10000000)");
  }
  const baseUrl=env.DOMINION_BASE_URL??"http://127.0.0.1:11434/v1";
  if(provider==="ollama"){
    const url=new URL(baseUrl);
    if(url.protocol!=="http:"&&url.protocol!=="https:")throw Error("Invalid Ollama URL");
  }
  return Object.freeze({host,port,provider,model,baseUrl,dataDir,workspace,
    enableActions:env.DOMINION_ENABLE_ACTIONS==="1",maxConversationTokens});
}
