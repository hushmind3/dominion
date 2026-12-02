# DOMINION — Pi Native

Fresh implementation. The active agent runtime is the official Earendil Works Pi Durable 1.7.0. There is no inherited Rust agent loop, no Rust-to-Node bridge, and no legacy DOMINION database or prompt-engine compatibility code.

## Install

Requires Node.js 22.19+ (24 recommended). In a terminal at the repository root:

    npm install --ignore-scripts
    npm start

Open http://127.0.0.1:4322.

The default model is a local Ollama model called qwen3:8b. It must already be installed and served through Ollama. The application does not install model weights or silently make paid API calls.

For other models, set DOMINION_PROVIDER and DOMINION_MODEL to an official Pi provider/model. Supported provider IDs: ollama, openai, anthropic, openrouter. Their own API-key environment variables are used by Pi AI. Example:

    DOMINION_PROVIDER=anthropic DOMINION_MODEL=claude-sonnet-4-5 npm start

Only run that example if the corresponding provider/model and key are configured. For a custom local Ollama endpoint set DOMINION_BASE_URL to the OpenAI-compatible /v1 URL.

## Tools

By default, Pi has the official read tool, tool_search and Code Mode (the code mode can only call the tools actually registered). For the official Pi write/edit/bash coding tools, explicitly start with:

    DOMINION_ENABLE_ACTIONS=1 npm start

Write/edit/bash (including nested Code Mode tool calls) require a separate one-shot owner approval from the console. Unapproved, timed-out, cancelled and unreviewable commands are blocked by Pi’s native ToolTask hook. Approved tools still run with the host user’s file/process permissions: use only on your trusted machine and workspace. The server binds to loopback only and rejects foreign Host headers. DOMINION_WORKSPACE selects the working directory; DOMINION_DATA selects where each Pi SQLite session is stored (default .data).

## API

- GET /api/health
- GET /api/sessions
- GET /api/sessions/{id}/messages
- POST /api/sessions/{id}/messages with JSON text, optional requestId and optional `checks` (max 8 relative workspace file criteria: `fileExists`, `fileAbsent`, `fileContains`, `fileSha256`, `jsonFieldEquals`). A model answer is not counted as a verified file task: mismatches return HTTP 422 with concrete check results. Without checks, `verified` is null.
- GET /api/sessions/{id}/events — Pi native view over SSE
- GET /api/sessions/{id}/usage — Pi UsageDoc
- GET /api/approvals — pending effect approvals
- POST /api/approvals/{uuid} with JSON `{"allow":true|false}` — resolve one pending Pi tool call

All historical model, tool and compaction state belongs to Pi Durable, not a second DOMINION orchestrator.

## Tests

    npm run check
    npm test

PI_INTEGRATION_TEST=1 enables actual Pi Durable + SQLite + local mock OpenAI-compatible SSE provider integrations, including a native write operation denied and then approved through the owner gate and independently checked on disk, without paid credentials. Branch3 CI installs all pinned Pi packages using Node 24 and runs the integration automatically.

Current scope: foundational chat/agent runtime, native tools, persistent sessions and minimal web console. This is not yet the previous full DOMINION feature set. Refer to docs/HANDOFF.md.

## Real task acceptance evaluation

To grade actual file output rather than model-written success messages, run the local Pi backend with a model and explicitly enable the official writing tools:

    DOMINION_ENABLE_ACTIONS=1 npm start

In another terminal:

    npm run evaluate -- --allow-effects

Approve the exact tool commands in the local browser while evaluation runs. The suite checks 3 scenarios: Markdown creation, a webpage and structured JSON correctness. It records verification successes, elapsed time, and native Pi usage-ledger tokens, and writes ignored \`evaluation-results-*.json\`. **No benchmark score is claimed until the real model run completes and the files pass acceptance.** This is a reproducible project baseline, not a public leaderboard score.
