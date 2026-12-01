// Owner budget and reasoning policy. Pi remains the model and context engine.
export function createRunBudget(limits, plainMode, clock = Date.now, prior = {}) {
  const started = clock();
  const maxCalls = Math.min(limits.maxModelCalls, limits.maxSteps, plainMode ? 1 : Infinity);
  const tokens = { input: 0, output: 0, cacheRead: 0, cacheWrite: 0, total: 0 };
  const count = value => Number.isSafeInteger(value) && value >= 0 ? value : 0;
  for (const key of Object.keys(tokens)) tokens[key] = count(prior.tokens?.[key]);
  let calls = count(prior.calls), exceeded = false;
  return {
    denial() {
      const reason = calls >= maxCalls ? "Model-call budget exhausted"
        : tokens.total >= limits.maxEstimatedTokens ? "Token budget exhausted"
        : clock() - started >= limits.maxElapsedMs ? "Run deadline exceeded" : null;
      if (reason) exceeded = true;
      return reason;
    },
    begin() { calls++; },
    settle(usage) {
      for (const [key, field] of Object.entries({
        input: "input", output: "output", cacheRead: "cacheRead", cacheWrite: "cacheWrite", total: "totalTokens"
      })) {
        const value = usage?.[field];
        if (Number.isSafeInteger(value) && value >= 0) tokens[key] += value;
      }
      if (tokens.total > limits.maxEstimatedTokens) exceeded = true;
    },
    snapshot() { return { calls, exceeded, tokens: { ...tokens } }; }
  };
}

export function resolveThinkingLevel(effort, requested, available) {
  if (typeof effort === "string" && effort.length) {
    const level = effort === "none" ? "off" : effort;
    if (!available.includes(level)) throw Error("Requested Pi thinking level is unavailable: " + effort);
    return level;
  }
  if (requested === false) {
    if (!available.includes("off")) throw Error("Selected Pi model cannot disable thinking");
    return "off";
  }
  if (requested === true) {
    const level = ["medium", "low", "minimal", "high", "xhigh", "max"]
      .find((value) => available.includes(value));
    // The UI default is a preference, not an explicit effort.
    if (!level && available.includes("off")) return "off";
    if (!level) throw Error("Selected Pi model does not support an explicit thinking level");
    return level;
  }
  return null; // Preserve the SDK's effective configured level.
}
