# DOMINION

**A local-first AI desktop workspace built with Rust and Tauri.**  
Chat naturally without forced coding clutter, run multi-persona rooms with 9+ models, or hand over real file and shell work behind explicit approval gates—using your own cloud API keys or local models.

[Website](https://dominionai.kr) · [Releases](https://github.com/hushmind3/dominion/releases) · [한국어 README](./README.ko.md)

<p align="center"><img src="docs/images/dominion-architecture.png" alt="DOMINION Architecture — Your AI. Your Choice." width="760" /></p>

<p align="center">
  <img src="docs/01-multi-agent-room.webp" alt="Multi-agent room" width="48%" />
  <img src="docs/02-chat-workspace.webp" alt="Workspace chat" width="48%" />
</p>

---

## Why DOMINION?

Most AI interfaces trap you between shallow web chat tabs and hyper-aggressive coding assistants. DOMINION gives you one local workspace where **conversation and execution stay cleanly separated**:

- **Clean Chat vs. Agent Mode**  
  Casual conversations stay fast and focused—no dumping dozens of tool schemas or dragging old coding tasks into a simple greeting. Switch into Agent mode only when you actually want the model to inspect files, run commands, or use tools.

- **Multi-Agent Rooms (9+ Participants)**  
  Put different models and personas in the same room. Each participant keeps its own persona, read cursor, and turn tracking in local SQLite, so late replies don't derail or hallucinate over newer messages.

- **Local & Cloud Freedom**  
  Bring your own **OpenAI / Anthropic / OpenAI-compatible** API keys, or run completely offline with **Ollama, llama.cpp, LM Studio, or Apple MLX**.

- **Safe by Default**  
  File edits and shell commands sit behind approval gates. Tool calls, job states, and recovery checkpoints are persisted locally in SQLite rather than trusting whatever a model claims it "finished."

- **MCP Tools & Memory**  
  Connect Model Context Protocol (MCP) servers and keep durable, searchable local memory without needing an external database server.

---

## Quick Start

### Desktop App (Recommended)
Download the latest installer from [**GitHub Releases**](https://github.com/hushmind3/dominion/releases):
- **macOS (Apple Silicon):** `.dmg`
- **Windows (x64):** `.exe` (NSIS installer)

*(Note: Prebuilt installers are currently unsigned, so your OS may show a standard security prompt on first launch.)*

### Run from Source
Make sure **Rust** and **Node.js** are installed, then run:

```bash
git clone https://github.com/hushmind3/dominion.git
cd dominion
./start-dominion.command
```

Setup and configuration details are available in [`docs/GETTING-STARTED.md`](./docs/GETTING-STARTED.md).

---

## Under the Hood

DOMINION pairs a **Rust** execution core (`crates/`) with a **TypeScript / React** desktop interface (`web/`), backed by SQLite state persistence and bounded context engineering (`packages/sdk-typescript`).

- Designed for long-running sessions with bounded working views and stable prefixes (measured up to ~83% lower wire traffic over 100-turn mock runs compared to unbounded replay).
- Crash-safe turn idempotency, explicit permission gates, and honest telemetry (unknown provider metrics stay `unknown`, never fabricated).

For deeper technical details and architecture notes, check [`docs/`](./docs) and [Releases](https://github.com/hushmind3/dominion/releases).

---

## License

[MIT](./LICENSE)
