// Pi is the ONLY model/agent loop. Tool authority remains in the DOMINION Rust host.
import { createAgentSession, DefaultResourceLoader, createToolSearchExtension, createCodemodeExtension, ModelRuntime, SessionManager, SettingsManager } from "@earendil-works/pi-coding-agent";
import { Type } from "typebox";
import { createAssistantMessageEventStream } from "@earendil-works/pi-ai";
import { createRunBudget, resolveThinkingLevel } from "./policy.mjs";
const MAX_LINE_BYTES = 40 * 1024 * 1024; // Owner-bound images: 24 MiB total source
const pending = new Map();
let buffer = Buffer.alloc(0), initial = null, hostDisconnected = false;
const send = (value) => process.stdout.write(JSON.stringify(value) + "\n");
function receive(line) {
  const record = JSON.parse(line);
  if (initial) { const resolve = initial; initial = null; resolve(record); return; }
  if (["tool_result", "model_admission_result"].includes(record.type) && typeof record.id === "string") {
    const key = record.type + ":" + record.id;
    const resolve = pending.get(key);
    if (resolve) { pending.delete(key); resolve(record); }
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
  hostDisconnected = true;
  if (initial) { const resolve = initial; initial = null; resolve({ type: "disconnected" }); }
  for (const resolve of pending.values()) resolve({ ok: false, error: "Host disconnected" });
  pending.clear();
});
const ready = new Promise((resolve) => { initial = resolve; });
async function requestHost(request, replyType, signal) {
  if (hostDisconnected || signal?.aborted) return { ok: false, error: "Host disconnected or cancelled" };
  const key = replyType + ":" + request.id;
  if (pending.has(key)) return { ok: false, error: "Duplicate host request ID" };
  const reply = new Promise((resolve) => pending.set(key, resolve));
  const abort = () => {
    const resolve = pending.get(key);
    if (resolve) { pending.delete(key); resolve({ ok: false, error: "Cancelled" }); }
  };
  signal?.addEventListener("abort", abort, { once: true });
  try { send(request); return await reply; }
  finally { signal?.removeEventListener("abort", abort); pending.delete(key); }
}
function makeTool(spec, deferred = false) {
  return {
    name: spec.name,
    label: spec.name,
    description: spec.description,
    parameters: Type.Unsafe(spec.schema),
    exposure: deferred ? "deferred" : "direct",
    defaultActive: !deferred,
    executionMode: "sequential",
    async execute(id, args, signal) {
      const value = await requestHost({ type: "tool_call", id, name: spec.name, arguments: args },
        "tool_result", signal);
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
  // Upstream resource lifecycle, without unapproved project auto-execution.
  const deferred = new Set(config.deferredTools ?? []);
  const allowed = config.tools.map((tool) => tool.name);
  if (new Set(allowed).size !== allowed.length ||
      allowed.some((name) => !name || name.includes("*") || /^[+-]/.test(name) ||
        ["tool_search", "codemode"].includes(name)) ||
      [...deferred].some((name) => !allowed.includes(name))) throw Error("Invalid frozen Pi tool catalog");
  const discovery = !config.plainMode && deferred.size > 0;
  const localTools = discovery ? ["tool_search", "codemode"] : [];
  const settingsManager = SettingsManager.inMemory({
    defaultProjectTrust: "never",
    cacheWarming: "off",
    compaction: { enabled: !config.plainMode },
    retry: { enabled: false, maxRetries: 0, provider: { maxRetries: 0 } },
  });
  settingsManager.setProjectTrusted(false);
  const resourceLoader = new DefaultResourceLoader({
    cwd: config.cwd, agentDir: config.agentDir, settingsManager,
    noExtensions: true, noSkills: true, noContextFiles: true,
    noPromptTemplates: true, noThemes: true,
    extensionFactories: discovery ? [
      createToolSearchExtension(),
      createCodemodeExtension({ mode: "on", models: false }),
    ] : [],
    systemPromptOverride: () => config.plainMode ? config.systemPrompt : undefined,
    appendSystemPromptOverride: () => config.plainMode ? [] : [config.systemPrompt || "Follow the owner's task."],
  });
  await resourceLoader.reload();
  if (resourceLoader.getExtensions().errors.length) throw Error("Pi resource initialization failed");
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
    cwd: config.cwd, agentDir: config.agentDir, modelRuntime: runtime, model,
    ...(config.plainMode ? { thinkingLevel: "off" } : {}),
    sessionManager: manager,
    // A failed or unacknowledged paid POST is not safe to replay. Rust keeps
    // the ambiguous execution under needs_review instead of Pi retrying it.
    settingsManager, resourceLoader, tools: [...allowed, ...localTools],
    customTools: config.tools.map((spec) => makeTool(spec, deferred.has(spec.name))),
  }));
  session.setActiveToolsByName([...allowed.filter((name) => !deferred.has(name)), ...localTools]);
  const frozen = new Set([...allowed, ...localTools]);
  const assertFrozenRegistry = () => {
    if (session.getAllTools().some((tool) => !frozen.has(tool.name))) throw Error("Unapproved Pi tool registered");
    if (localTools.some((name) => !session.getActiveToolNames().includes(name))) throw Error("Pi built-in orchestration tool unavailable");
  };
  assertFrozenRegistry();
  const level = resolveThinkingLevel(config.thinkingEffort, config.thinkingRequested, session.getAvailableThinkingLevels());
  if (level !== null) session.setThinkingLevel(level);
  // Keep Pi's own finalization hook; plain chat stops only after it runs.
  const finishTurn = session.agent.finishTurn;
  if (config.plainMode) session.agent.finishTurn = async (turn, signal) => {
    await finishTurn?.(turn, signal);
    return { action: "end" };
  };
  const startedAt = Date.now();
  const budget = createRunBudget(config.limits, config.plainMode);
  let toolCalls = 0, toolLimitExceeded = false, modelSequence = 0, firstTokenMs = null;
  // Pi 1.7.0's SDK calls ModelRuntime.streamSimple for conversational requests
  // AND compaction. Guard that actual stream boundary, not message_start
  // (which is emitted after the provider request has already begun).
  const originalStream = runtime.streamSimple.bind(runtime);
  runtime.streamSimple = (selected, context, options) => {
    const out = createAssistantMessageEventStream();
    const id = "model-" + (++modelSequence);
    const fail = (reason) => {
      const stopReason = options?.signal?.aborted ? "aborted" : "error";
      const error = { role: "assistant", content: [], api: selected.api,
        provider: selected.provider, model: selected.id,
        usage: { input: 0, output: 0, cacheRead: 0, cacheWrite: 0, totalTokens: 0,
          cost: { input: 0, output: 0, cacheRead: 0, cacheWrite: 0, total: 0 } },
        stopReason, errorMessage: String(reason), timestamp: Date.now() };
      out.push({ type: "error", reason: stopReason, error });
      out.end();
    };
    void (async () => {
      let admitted = false;
      try {
        if (selected.provider !== model.provider || selected.id !== model.id) throw Error("Pi attempted to change the pinned route");
        const denial = budget.denial();
        if (denial) throw Error(denial);
        const approval = await requestHost({ type: "model_admission", id }, "model_admission_result", options?.signal);
        if (!approval.ok) throw Error(approval.error || "Model request rejected by host");
        admitted = true;
        if (options?.signal?.aborted) throw Error("Cancelled before dispatch");
        budget.begin();
        const source = originalStream(selected, context, { ...options, maxRetries: 0 });
        for await (const event of source) {
          if (event.type === "done" || event.type === "error") {
            const result = event.type === "done" ? event.message : event.error;
            budget.settle(result.usage);
            send({ type: "model_settled", id, usage: result.usage,
              stopReason: result.stopReason,
              rateLimited: result.stopReason === "error" && /\b429\b/.test(result.errorMessage || "") });
            admitted = false;
            out.push(event);
            out.end();
            return;
          }
          out.push(event);
        }
        throw Error("Pi model stream closed without a terminal result");
      } catch (error) {
        if (admitted) send({ type: "model_settled", id, outcomeUnknown: true });
        fail(error instanceof Error ? error.message : error);
      }
    })();
    return out;
  };
  session.subscribe((event) => {
    if (event.type === "tool_execution_start" && ++toolCalls > config.limits.maxToolCalls) {
      toolLimitExceeded = true; void session.abort();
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
  await session.bindExtensions({});
  assertFrozenRegistry();
  send({ type: "ready", thinkingLevel: session.thinkingLevel });
  await session.prompt(config.prompt, config.images?.length ? { images: config.images } : undefined);
  const assistant = session.messages.filter((m) => m.role === "assistant").at(-1);
  const stats = session.getSessionStats();
  const modelBudget = budget.snapshot();
  const tokensDelta = modelBudget.tokens;
  const reasoning = assistant?.content?.filter((part) => part.type === "thinking")
    .map((part) => part.thinking).filter(Boolean).join("\n") ?? "";
  const disallowed = config.plainMode &&
    assistant?.content?.some((part) => part.type === "toolCall");
  send({ type: "done", answer: disallowed ? null : (session.getLastAssistantText() ?? null),
    reasoning, firstTokenMs: firstTokenMs ?? Date.now() - startedAt,
    modelElapsedMs: Date.now() - startedAt,
    modelCalls: modelBudget.calls, toolCalls, stats, tokensDelta,
    limitsExceeded: modelBudget.exceeded || toolLimitExceeded,
    providerError: disallowed || assistant?.stopReason === "error" || assistant?.stopReason === "aborted" });
} catch (error) {
  send({ type: "error", error: String(error instanceof Error ? error.message : error) });
  process.exitCode = 1;
} finally { session?.dispose(); }
