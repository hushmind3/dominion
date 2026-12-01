import test from "node:test";
import assert from "node:assert/strict";
import { createRunBudget, resolveThinkingLevel } from "./policy.mjs";
const limits = { maxSteps: 2, maxModelCalls: 4, maxEstimatedTokens: 100, maxElapsedMs: 500 };
test("owner step limit denies a third actual provider call", () => {
  const budget = createRunBudget(limits, false);
  assert.equal(budget.denial(), null);
  budget.begin();
  budget.settle({ input: 10, output: 2, cacheRead: 5, cacheWrite: 1, totalTokens: 18 });
  assert.equal(budget.denial(), null);
  budget.begin();
  budget.settle({ input: 3, output: 1, totalTokens: 4 });
  assert.equal(budget.denial(), "Model-call budget exhausted");
  assert.deepEqual(budget.snapshot(), { calls: 2, exceeded: true,
    tokens: { input: 13, output: 3, cacheRead: 5, cacheWrite: 1, total: 22 } });
});
test("plain conversation has one actual model request", () => {
  const budget = createRunBudget(limits, true);
  assert.equal(budget.denial(), null);
  budget.begin();
  assert.equal(budget.denial(), "Model-call budget exhausted");
});
test("usage from a compaction or assistant request counts equally", () => {
  const budget = createRunBudget(limits, false);
  budget.begin();
  budget.settle({ totalTokens: 101 });
  assert.equal(budget.snapshot().exceeded, true);
  assert.equal(budget.denial(), "Token budget exhausted");
});
test("deadline stops admission even without an assistant message", () => {
  let now = 0;
  const budget = createRunBudget(limits, false, () => now);
  now = 500;
  assert.equal(budget.denial(), "Run deadline exceeded");
});
test("explicit owner thinking settings are not silently downgraded", () => {
  const levels = ["off", "low", "medium", "high"];
  assert.equal(resolveThinkingLevel("high", false, levels), "high");
  assert.equal(resolveThinkingLevel("none", true, levels), "off");
  assert.equal(resolveThinkingLevel(null, true, levels), "medium");
  assert.equal(resolveThinkingLevel(null, true, ["off"]), "off");
  assert.throws(() => resolveThinkingLevel("high", true, ["off"]), /unavailable/);
  assert.equal(resolveThinkingLevel(null, null, levels), null);
  assert.throws(() => resolveThinkingLevel("xhigh", true, levels), /unavailable/);
  assert.throws(() => resolveThinkingLevel(null, false, ["high"]), /cannot disable/);
});

test("a recovered submission keeps its original model and token budget",()=>{
  const budget=createRunBudget(limits,false,Date.now,{calls:1,tokens:{input:10,output:5,total:15}});
  assert.equal(budget.snapshot().calls,1);
  assert.equal(budget.denial(),null);budget.begin();budget.settle({totalTokens:5});
  assert.equal(budget.snapshot().tokens.total,20);
  assert.equal(budget.denial(),"Model-call budget exhausted");
});
