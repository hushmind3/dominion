import { createModels, createProvider } from "@earendil-works/pi-ai";
import { openAICompletionsApi } from "@earendil-works/pi-ai/api/openai-completions.lazy";
import { openaiProvider } from "@earendil-works/pi-ai/providers/openai";
import { anthropicProvider } from "@earendil-works/pi-ai/providers/anthropic";
import { openrouterProvider } from "@earendil-works/pi-ai/providers/openrouter";

// Provider registry belongs to official pi-ai. No DOMINION model stream/agent loop.
export function setupModels(config){
  const models=createModels();
  if(config.provider==="openai")models.setProvider(openaiProvider());
  else if(config.provider==="anthropic")models.setProvider(anthropicProvider());
  else if(config.provider==="openrouter")models.setProvider(openrouterProvider());
  else{
    models.setProvider(createProvider({
      id:"ollama",name:"Ollama",baseUrl:config.baseUrl,
      auth:{apiKey:{name:"Local Ollama",resolve:async()=>({auth:{}})}},
      models:[{
        id:config.model,name:config.model,
        api:"openai-completions",provider:"ollama",baseUrl:config.baseUrl,
        reasoning:false,input:["text"],
        cost:{input:0,output:0,cacheRead:0,cacheWrite:0},
        contextWindow:32768,maxTokens:8192,
        compat:{supportsDeveloperRole:false,supportsReasoningEffort:false}
      }],
      api:openAICompletionsApi()
    }));
  }
  if(!models.getModel(config.provider,config.model)){
    throw new Error("Pi model not registered for provider "+config.provider+": "+config.model);
  }
  return models;
}
