import test from "node:test";
import assert from "node:assert/strict";
import { readConfig } from "../src/config.mjs";
import { makeBudgetExtension, usageTokens } from "../src/budget.mjs";

test("Pi native usage ledger counts output, cache and reasoning exactly once",()=>{
  assert.equal(usageTokens(null),0);
  assert.equal(usageTokens({models:{
    "ollama/qwen3":{totalTokens:2500,input:1000,output:500,cacheRead:1000},
    "anthropic/sonnet":{totalTokens:670},
    "unknown":{totalTokens:-1}
  },tools:{"write":{totalTokens:100}}}),3170);
});
test("Owner sets a valid positive per-conversation cap",()=>{
  assert.equal(readConfig({DOMINION_MAX_CONVERSATION_TOKENS:"1000"}).maxConversationTokens,1000);
  assert.throws(()=>readConfig({DOMINION_MAX_CONVERSATION_TOKENS:"0"}),/Invalid/);
  assert.throws(()=>readConfig({DOMINION_MAX_CONVERSATION_TOKENS:"9999999999"}),/Invalid/);
  assert.throws(()=>makeBudgetExtension(0),/positive/);
  assert.equal(makeBudgetExtension(10000).name,"dominion-model-budget");
});
