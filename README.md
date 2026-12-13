# DOMINION

<p align="center"><img src="src-tauri/icons/icon.png" alt="DOMINION" width="90" /></p>
<p align="center"><strong>Your models. Your workspace. A local-first AI agent runtime.</strong></p>
<p align="center"><a href="README.ko.md">한국어</a> · <strong>English</strong> · <a href="LICENSE">MIT</a> · <a href="PRIVACY.md">Privacy Policy</a> · <a href="https://github.com/hushmind3/dominion/releases">Downloads</a> · <a href="https://dominionai.kr">dominionai.kr</a></p>

[![M8ven Score](https://m8ven.ai/badge/mcp/hushmind3-dominion-rust-ve8sm6?v=4687b6e0540eccec6d66a301c2688614)](https://m8ven.ai/mcp/hushmind3-dominion-rust-ve8sm6?s=readme)

DOMINION is a **local-first AI agent workspace**: a native Rust execution engine,
a React/Vite interface and **Tauri 2 desktop apps for macOS (Apple Silicon) and
Windows**. Bring an OpenAI or Anthropic key or your own local models. Every tool
call passes an approval gate and leaves an execution receipt, and your
conversations, agents and memories stay on your machine — or follow your Google
account across your machines through **DOMINION Cloud**.

<p align="center">
  <img src="docs/01-multi-agent-room.webp" alt="Multi-agent room" width="48%" />
  <img src="docs/02-chat-workspace.webp" alt="Workspace chat" width="48%" />
</p>

## Features

### Local-first, with DOMINION Cloud when you want it

- **One engine, two shells.** The Rust engine owns sessions, model calls,
  approvals, execution and effect journals; the same code ships as a macOS
  **`.dmg` (Apple Silicon)** and a Windows **`.exe`** installer, and can also run
  headless as a local HTTP/SSE server.
- **Google sign-in and per-account sync.** Sign in once in your system browser
  (loopback callback, S256 PKCE, no password handed to the app). You can then
  sync conversations, agents, memories and assistant settings to your own
  account in Cloudflare D1 with conflict-safe snapshots, and pull them back on
  another signed-in machine.
- **Use this PC's models from another PC.** Machines registered to the same
  account publish their local models — Ollama, LM Studio, llama.cpp or any
  OpenAI-compatible loopback endpoint — as `device/<id>/<model>` choices.
  Selecting one relays the request to that machine; only model ids, names and
  context sizes are published, while provider API keys stay in the local vault.
  Relay requests are served only to the account that registered the device.
- **Model choice and honesty.** OpenAI/Anthropic APIs, Codex, Cloudflare and
  local endpoints share one admission path. A stated per-endpoint capability
  denial (tools or plain text) is still enforced when a fallback model is picked.
- **Chat or agent, explicitly.** New 1:1 conversations start in direct model
  chat. Pick an agent in the composer when you want tool execution, approvals and
  verified work. Direct chat keeps its transcript and usage in the same native
  journal, but does not apply agent instructions, tool calls or automatic learning.

### Multi-agent rooms (9+ participants)

- **A room, not a chain.** Put nine, or up to 32, agents in one room; each keeps
  its own persona, provider/model choice and reasoning settings.
- **Durable transcript, durable cursors.** Every room message is a committed
  `RoomEvent` in SQLite with a monotonic sequence. Each agent's read cursor
  records the exact message IDs it actually received, so a delayed reply cannot
  claim evidence from a newer owner turn.
- **Bounded context per model.** Each participant gets a bounded, source-aware
  working view built from roles, the current question and confirmed state, not
  the whole room. A matched historical owner message can bring its committed
  answer into that view within the same budget.
- **Team tasks.** A roster-level collaboration task fans work out to the room and
  keeps each participant's usage evidence on the same record.

### Context and token management

- **Automatic compaction.** A session summarizes older history once its
  unsummarized tail reaches **80% of that route's own budget** — the model's
  declared context minus output reserve and fixed instructions. A 256K route
  keeps its proportional headroom; only a route that reports a smaller window
  compacts sooner. Nothing older is deleted from storage, and protected owner
  instructions never enter the summary.
- **Real accounting, not estimates passed off as facts.** Every call records
  prompt/output tokens, provider-reported cache reads/writes, and whether a value
  was estimated. Unknown cache telemetry stays **unknown**, never an invented
  zero. Session totals include auxiliary calls, and configured cache rates can be
  used for cost settlement.
- **Measured wire savings.** A real-process test through the Rust HTTP/SSE
  runtime against unbounded history replay measured **4.9% less request JSON over
  10 turns** and **83.2% less over 100 turns**. These are wire bytes, not a billed
  token or price-reduction claim.

### Standard market and extensions

- **Official MCP Registry, read live.** The MCP market searches the public
  registry (`registry.modelcontextprotocol.io`) for the latest published
  versions, so a renamed or new server appears without an app update.
- **Claude Code / Codex marketplaces.** Paste `owner/repo`, a GitHub tree or raw
  URL, or a `marketplace.json` URL. DOMINION reads
  `.claude-plugin/marketplace.json`, `.agents/plugins/marketplace.json`,
  `marketplace.json`, `.claude-plugin/plugin.json`, `.codex-plugin/plugin.json`
  or `plugin.json`, resolves relative, `github`/`git`/`git-subdir` and HTTPS
  plugin sources, and shows each plugin's skills, commands, agents and MCP
  declarations before installing. Installation imports every bundled `SKILL.md`
  as a skill; an entry with no bundle says so instead of pretending it installed.
- **AI trends feed.** The **AI trends** tab in Settings → Connections proxies the
  curated Korean feed at [dominionai.kr/ai-trends.html](https://dominionai.kr/ai-trends.html)
  (`/data/ai-trends.json`), caches it for ten minutes and serves the last copy
  marked stale instead of blanking the tab.
- **Native tools with approval gates.** File read/write, shell, browser control,
  HTTP fetch and a web search that needs **no API key** (DuckDuckGo HTML/Lite
  plus a Bing RSS fallback) run through the same permission, schema, budget,
  cancellation and effect-journal pipeline as MCP tools.
- **Extensions without forking the core.** MCP servers, long-term memory, skills
  and messaging channels attach through the backend extension host, with tool
  admission re-checked at execution time. Turning memory off never deletes
  transcripts; turning channels off does not disable chat.

## Download

Installers are on [GitHub Releases](https://github.com/hushmind3/dominion/releases):
**Apple Silicon DMG** and **Windows x64 NSIS EXE**. Builds are not code-signed,
so install a build you trust through your OS's normal security confirmation.

Artifacts and checksums come from the **same tagged source commit**, and a
release is published only after the macOS and Windows native jobs pass. A green
frontend typecheck is not evidence of a working desktop build.

## Developer

Requirements: **Rust stable**, **Node.js 24.12+**, npm, and your OS's
[Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/) (MSVC build
tools and WebView2 on Windows, Xcode tools on macOS).

```bash
git clone https://github.com/hushmind3/dominion.git
cd dominion
npm ci --prefix web
npm run typecheck --prefix web
npm run build --prefix web
cargo test --locked --workspace
```

Local development server (two terminals):

```bash
npm run dev:server --prefix web
npm run dev --prefix web
```

Native packaging on a supported OS:

```bash
node scripts/check-release-contract.mjs
node scripts/build-desktop.mjs
```

Read the [core / algorithm separation contract](docs/CORE-ALGORITHM-BOUNDARY-2026.md)
first: the core exposes execution interfaces only, while planning, tool choice
and task decomposition policies live in replaceable addons.

More documents: [getting started](docs/GETTING-STARTED.md),
[desktop setup](docs/DESKTOP.md), [engine architecture](ENGINE.md),
[harness semantics](docs/HARNESS.md),
[extension host](docs/EXTENSION-HOST-2026-11-20.md),
[account connections](docs/ACCOUNT-CONNECTIONS.md),
[TypeScript SDK](packages/sdk-typescript/README.md) and
[embeddable Rust SDK](crates/dominion-agent-sdk/README.md).

### System map

| Layer | Implementation |
| --- | --- |
| Core execution and durable effects | [dominion-core contracts](crates/dominion-core/src/runtime_port.rs), [effect journal](crates/dominion-core/src/journal.rs) |
| Agent loop and orchestration | [dominion-algorithms](crates/dominion-algorithms/src/engine.rs), [chat runtime regression tests](src/engine/chat/tests.rs) |
| Algorithm/host contract | [TurnStrategyPort](crates/dominion-core/src/strategy.rs), [product composition](src/addons/runtime_hooks.rs), [replaceable decisions](src/addons/strategies/turn_policy.rs) |
| Agent orchestration and tool admission | [chat runtime](src/engine/chat/runtime.rs), [native gateway](src/engine/chat/runtime/tool_dispatch.rs) |
| Private-chat context compilation | [Context Engine](src/engine/chat/context_engine.rs), [continuity](src/engine/chat/continuity.rs) |
| Compaction and token budget | [compaction](src/addons/knowledge/compact.rs), [context budget](src/engine/chat/provider/context_budget.rs) |
| Group state, memory and provider continuity | [rooms](src/addons/integrations/rooms.rs), [room context](src/addons/integrations/chat_room_context.rs), [continuity](src/engine/chat/continuity.rs) |
| Durable RoomEvent / per-agent read cursor | [RoomEvent journal](src/db/room_events.rs), [per-agent cursor](src/db/room_cursor.rs), [room replay API](src/api/rooms/mod.rs) |
| DOMINION Cloud sign-in, sync and device relay | [Google sign-in](src/api/cloud_auth.rs), [per-account link](src/api/cloud_link.rs), [gateway](cloud/README.md) |
| Standard market and AI trends | [market API](src/api/market.rs), [market UI](web/src/pages/extensions/StandardMarket.tsx), [MCP registry](src/api/extensions.rs) |
| Endpoint/model capability gate | [capability contract](src/addons/integrations/model_capabilities.rs), [gateway](src/addons/integrations/gateway.rs) |
| Native file/shell/browser/web tools | [tool schemas](src/engine/tools.rs), [web implementation](src/addons/integrations/native_web.rs) |
| Local API, durable records | [HTTP router](src/api/mod.rs), [SQLite store](src/db.rs) |
| React interface | [App](web/src/App.tsx), [workspace shell](web/src/components/WorkspaceShell.tsx) |
| Native desktop | [Tauri configuration](src-tauri/tauri.conf.json), [build script](scripts/build-desktop.mjs) |
| TypeScript SDK | [SDK client](packages/sdk-typescript/src/index.ts) |

### How a turn runs

One owner request enters the Rust API, is compiled into a scoped task, passes
provider selection and a bounded model/tool loop, then persists results,
approvals, tool receipts and verification status in SQLite. An optional
`clientTurnId` UUID identifies one logical owner message; a retry with the same
key is refused after the owner turn is persisted, so an interrupted SSE response
cannot duplicate tool effects.

A model-generated success message **does not** replace independent completion
evidence in agent mode. Direct chat answers without attempting external actions
or marking them verified. Mutating and discovered MCP tools pass the same
permission, schema, cancellation and effect-journal gates.

### Context selection details

Ordinary 1:1 chat uses a separate private Context Engine. SQLite keeps the
original conversation and evidence; only model-visible history, contextual
retrieval and tool contracts are selected.

- **Stable stateful prefix:** an unchanged contextual snapshot is anchored once
  before the transcript; edits or revocations trigger an explicit rebase. A Codex
  WebSocket `previous_response_id` is reused only for a compatible chain.
- **Small social turns:** an unmistakable greeting does not replay a previous
  coding task, enumerate MCP servers or inject unrelated skill data, and date
  metadata is emitted only for a date-relevant question.
- **Capacity-aware input:** history is bounded by model context, output reserve,
  static instructions, selected retrieval and tool-schema cost, in addition to
  the private 32KB history / 12,000-token working-view bounds. The newest owner
  input is preserved even when large.

### Native execution contracts

The Codex WebSocket chain invalidates `previous_response_id` when tools, reasoning
settings or other provider request controls change, so a stale policy or persona
cannot leak across turns. After a real file or tool action has independently
satisfied its acceptance checks, the agent can persist a verified answer without
a redundant final model call. Program nodes labeled `parallel` run concurrently
only for independent read-only calls; shell commands, mutations and dependent
branches are serialized and their checkpoint records the effective mode from the
start. Focused GitHub CI exercises these paths on the real API and Rust engine.

A group room keeps every historical message on disk but sends a bounded,
source-aware working view to each model. Cache routing and optional provider
cache hints improve prefix reuse where the provider supports them; they do not
turn independent model requests into one persistent reasoning process. Cache-hit
tokens are reported only when the provider actually supplies them.

## Verification and release

- [Development Rust regressions](.github/workflows/ci.yml): focused Rust tests,
  frontend contract and build checks on `branch1` pushes.
- [Windows and Mac clean source execution](.github/workflows/source-install.yml):
  clean-checkout build and test on both operating systems.
- [Native release](.github/workflows/release.yml): macOS ARM64 and Windows x64
  test/build matrix; artifacts publish only when required jobs succeed.
- [Runtime structure check](scripts/check-runtime-architecture.mjs) and
  [version/sidecar check](scripts/check-release-contract.mjs).

## Contact

- Website and AI trends: <https://dominionai.kr>
- Questions, bugs and business: <support@dominionai.kr>
- Releases and changelog: <https://github.com/hushmind3/dominion/releases>

The [default branch](https://github.com/hushmind3/dominion/tree/branch1) is the
canonical development line.

**License:** MIT.

**Privacy:** the [Privacy Policy](PRIVACY.md) explains what the website and the
application do with personal data, and what never leaves your own computer.
