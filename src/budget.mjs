import { GenerationTask, UsageDoc, defineExtension, hook } from "@earendil-works/pi-durable";

// A pre-request admission gate using Pi's own committed usage ledger.
// This prevents further model calls after the threshold. The current model
// call can cross the threshold once; per-provider output limits remain intact.
export function usageTokens(usage){
  if(!usage?.models||typeof usage.models!=="object")return 0;
  let total=0;
  for(const model of Object.values(usage.models)){
    if(Number.isFinite(model?.totalTokens)&&model.totalTokens>0){
      total+=model.totalTokens;
    }
  }
  return total;
}
export function makeBudgetExtension(maxConversationTokens){
  if(!Number.isSafeInteger(maxConversationTokens)||maxConversationTokens<1){
    throw new RangeError("maxConversationTokens must be a positive integer");
  }
  return defineExtension({
    name:"dominion-model-budget",
    hooks:[hook(GenerationTask,{
      async beforeRequest(_request,api,context){
        const usage=await api.snapshot(UsageDoc,api.conversationId,context);
        if(usageTokens(usage)>=maxConversationTokens){
          throw new Error("Pi model token budget exhausted for this conversation; no new provider call was issued");
        }
      }
    })]
  });
}
