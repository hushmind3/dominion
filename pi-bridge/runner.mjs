// Pi is the ONLY model/agent loop. Tool authority remains in the DOMINION Rust host.
import { createAgentSession, createExtensionRuntime, ModelRuntime, SessionManager, SettingsManager } from "@earendil-works/pi-coding-agent";
import { Type } from "typebox";
const MAX_LINE_BYTES = 40 * 1024 * 1024; // Owner-bound images: 24 MiB total source
const pending = new Map();
let buffer = Buffer.alloc(0), initial = null;
const send = (value) => process.stdout.write(JSON.stringify(value) + "\n");
function receive(line) {
  const record = JSON.parse(line);
  if (initial) { const resolve = initial; initial = null; resolve(record); return; }
  if (record.type === "tool_result" && typeof record.id === "string") {
    const resolve = pending.get(record.id);
    if (resolve) { pending.delete(record.id); resolve(record); }
  }
}
process.stdin.on("data", (chunk) => {
  buffer = Buffer.concat([buffer, chunk]);
  if (buffer.length > MAX_LINE_BYTES && !buffer.includes(10)) throw Error("Pi bridge input too large");
  while (true) {
    const end = buffer.indexOf(10);
    if (end < 0) break;
    if (end > MAX_LINE_BYTES) throw Error("Pi bridge record too large");
    const line = buffer.subarray(0, end).toString("utf8").replace(/\r$/, "");
    buffer = buffer.subarray(end + 1);
    if (line) receive(line);
  }
});
process.stdin.on("end", () => {
  for (const resolve of pending.values()) resolve({ ok: false, error: "Host disconnected" });
  pending.clear();
});
const ready = new Promise((resolve) => { initial = resolve; });
function makeTool(spec) {
  return {
    name: spec.name,
    label: spec.name,
    description: spec.description,
    parameters: Type.Unsafe(spec.schema),
    executionMode: "sequential",
    async execute(id, args, signal) {
      const reply = new Promise((resolve) => pending.set(id, resolve));
      send({ type: "tool_call", id, name: spec.name, arguments: args });
      const abort = () => { const resolve = pending.get(id); if (resolve) { pending.delete(id); resolve({ ok: false, error: "Cancelled" }); } };
      signal?.addEventListener("abort", abort, { once: true });
      let value;
      try { value = await reply; } finally { signal?.removeEventListener("abort", abort); }
      if (!value.ok) throw Error(String(value.error || "Host tool rejected"));
      const serialized = JSON.stringify(value.result ?? null);
      return { content: [{ type: "text", text: serialized.length > 24000 ? serialized.slice(0, 24000) + "\n[truncated]" : serialized }], details: value.result };
    },
  };
}
let session;
try {
  const config = await ready;
  if (config.type !== "start" || !config.cwd || !config.model || !config.agentDir || !config.modelsPath) throw Error("Invalid Pi configuration");
  const runtime = await ModelRuntime.create({ authPath: config.agentDir + "/auth.json", modelsPath: config.modelsPath });
  const model = runtime.getModel("dominion-route", config.model);
  if (!model) throw Error("Pi route model unavailable: " + config.model);
  const resourceLoader = {
    getExtensions: () => ({ extensions: [], errors: [], runtime: createExtensionRuntime() }),
    getSkills: () => ({ skills: [], diagnostics: [] }),
    getPrompts: () => ({ prompts: [], diagnostics: [] }),
    getThemes: () => ({ themes: [], diagnostics: [] }),
    getAgentsFiles: () => ({ agentsFiles: [] }),
    getSystemPrompt: () => config.systemPrompt || "You are DOMINION. Complete the owner's task.",
    getSystemPromptSource: () => undefined,
    getAppendSystemPrompt: () => [],
    getAppendSystemPromptSources: () => [],
    extendResources: () => {}, reload: async () => {},
  };
  const manager = config.continueRecent
    ? SessionManager.continueRecent(config.cwd, config.sessionDir)
    : SessionManager.create(config.cwd, config.sessionDir);
  // Import legacy DOMINION transcripts ONLY for an otherwise empty Pi session.
  // The zero-usage metadata below represents imported history, not billed calls.
  if (manager.getEntries().every((entry) => entry.type !== "message")) {
    const zeroUsage = { input: 0, output: 0, cacheRead: 0, cacheWrite: 0, totalTokens: 0,
      cost: { input: 0, output: 0, cacheRead: 0, cacheWrite: 0, total: 0 } };
    for (const old of (config.initialHistory ?? [])) {
      if (!old.content || !["user", "assistant"].includes(old.role)) continue;
      const timestamp = old.createdAt ? Date.parse(old.createdAt) || Date.now() : Date.now();
      if (old.role === "user") manager.appendMessage({ role: "user", content: old.content, timestamp });
      else manager.appendMessage({ role: "assistant", content: [{ type: "text", text: old.content }],
        api: model.api, provider: model.provider, model: model.id,
        usage: { ...zeroUsage, cost: { ...zeroUsage.cost } }, stopReason: "stop", timestamp });
    }
  }
  ({ session } = await createAgentSession({
    cwd: config.cwd, agentDir: config.agentDir, modelRuntime: runtime, model, thinkingLevel: "off",
    sessionManager: manager,
    // A failed or unacknowledged paid POST is not safe to replay. Rust keeps
    // the ambiguous execution under needs_review instead of Pi retrying it.
    settingsManager: SettingsManager.inMemory({ compaction: { enabled: true }, retry: { enabled: false, maxRetries: 0 } }),
    resourceLoader, tools: config.tools.map((tool) => tool.name), customTools: config.tools.map(makeTool),
  }));
  // A plain chat has exactly one paid model completion. Pi's own
  // finishTurn boundary exits before a provider-proposed tool can cause a
  // second completion. DOMINION still supplies no callable tools.
  if (config.plainMode) session.agent.finishTurn = async () => ({ action: "end" });
  let modelCalls = 0, toolCalls = 0, limitsExceeded = false, chargedTokens = 0;
  let firstTokenMs = null;
  const startedAt = Date.now();
  // The post-completion usage ledger stops the next Pi model turn before
  // an over-budget chain can keep spending. A provider's current request
  // cannot be unbilled retroactively.
  const tokenCeiling = config.limits.maxEstimatedTokens || 250000;
  session.subscribe((event) => {
    if (event.type === "message_start" && event.message?.role === "assistant") {
      if (++modelCalls > Math.min(config.limits.maxModelCalls, config.limits.maxSteps ?? Infinity) || chargedTokens >= tokenCeiling
        || Date.now() - startedAt >= config.limits.maxElapsedMs) {
        limitsExceeded = true;
        void session.abort();
      }
    }
    if (event.type === "message_end" && event.message?.role === "assistant") {
      chargedTokens += Math.max(0, event.message.usage?.totalTokens ?? 0);
      if (chargedTokens > tokenCeiling) {
        limitsExceeded = true;
        void session.abort();
      }
    }
    if (event.type === "tool_execution_start" && ++toolCalls > config.limits.maxToolCalls) {
      limitsExceeded = true; void session.abort();
    }
    if (event.type === "message_update" && event.assistantMessageEvent?.type === "text_delta") {
      if (firstTokenMs === null) firstTokenMs = Date.now() - startedAt;
      send({ type: "delta", text: event.assistantMessageEvent.delta });
    }
    if (event.type === "message_update" && event.assistantMessageEvent?.type === "thinking_delta") {
      send({ type: "reasoning_delta", text: event.assistantMessageEvent.delta });
    }
    if (event.type === "tool_execution_start" || event.type === "tool_execution_end") {
      send({ type: "event", name: event.type, tool: event.toolName });
    }
  });
  const baselineTokens = session.getSessionStats().tokens;
  send({ type: "ready" });
  await session.prompt(config.prompt, config.images?.length ? { images: config.images } : undefined);
  const assistant = session.messages.filter((m) => m.role === "assistant").at(-1);
  const stats = session.getSessionStats();
  const tokensDelta = Object.fromEntries(["input","output","cacheRead","cacheWrite","total"]
    .map((key) => [key, Math.max(0, (stats.tokens[key] ?? 0) - (baselineTokens[key] ?? 0))]));
  const reasoning = assistant?.content?.filter((part) => part.type === "thinking")
    .map((part) => part.thinking).filter(Boolean).join("\n") ?? "";
  const disallowed = config.plainMode &&
    assistant?.content?.some((part) => part.type === "toolCall");
  send({ type: "done", answer: disallowed ? null : (session.getLastAssistantText() ?? null),
    reasoning, firstTokenMs: firstTokenMs ?? Date.now() - startedAt,
    modelElapsedMs: Date.now() - startedAt,
    modelCalls, toolCalls, stats, tokensDelta, limitsExceeded,
    providerError: disallowed || assistant?.stopReason === "error" || assistant?.stopReason === "aborted" });
} catch (error) {
  send({ type: "error", error: String(error instanceof Error ? error.message : error) });
  process.exitCode = 1;
} finally { session?.dispose(); }
