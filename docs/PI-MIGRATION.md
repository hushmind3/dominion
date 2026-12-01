# DOMINION branch3 — Pi harness replacement (2026-12-02)

## Decision

The native SDK/job agent execution entry no longer creates the in-house Rust ReActLoop. It calls Pi SDK 1.7.0 as a long-lived child process per job, through the checked-in JSONL bridge. Pi owns the model/agent/context/tool-call iteration; Rust is a capabilities/approval/SQLite host, not a competing planner.

## New native-job runtime

1. Native job -> src/host/execution/native_agent.rs -> pi_agent.rs -> pi-bridge/runner.mjs.
2. Rust chooses and pins the owner-configured provider/model and an allowed tool catalogue, then writes a checkpoint.
3. Pi createAgentSession initializes the model, contexts, compaction, retries and tools.
4. A Pi tool call comes to Rust over JSONL. Rust validates its frozen schema, journals the proposed effect, checks live job ownership, obtains approval and dispatches via the existing built-in or external registry. Pi gets only the result, not privileged tool handles.
5. Pi settles the agent turn. Rust writes DOMINION messages, verifies explicit acceptance criteria and saves Pi's own session token/cache statistics.
6. A crash or lost response never silently retries an unknown model call or tool effect. Preexisting Pi markers require review on restart.

## Run requirements

Node >= 22.19 and dependencies installed inside pi-bridge:

    cd pi-bridge && npm install --ignore-scripts

The Pi SDK package and TypeBox versions are pinned in package.json. The dependency lockfile, platform installer bundling and cross-OS packaging remain unverified. DOMINION_PI_NODE optionally overrides the Node binary; DOMINION_PI_BRIDGE may override the location of runner.mjs for packaged builds.

The DOMINION vault continues to hold credentials. The child receives its selected key via an environment variable; models.json stores only a variable reference. Pi per-job JSONL sessions live under DOMINION_DATA/pi-agent/<job-id>/sessions.

## Cache

Pi's session.getSessionStats() exposes tokens.input, tokens.output, tokens.cacheRead and tokens.cacheWrite. DOMINION records them in nativePiStats. The historic 18% cache-hit figure has not yet been remeasured; a code change is not proof of a higher cache hit rate.

## Unfinished work

- Chat and Room still enter src/conversation/chat/runtime.rs and retain an independent turn loop. They have NOT yet been migrated to Pi.
- In-house Rust algorithms/runtime crates still have chat and other callers. Remove their remaining code when those callers are migrated; do not delete required build dependencies prematurely.
- Pi native jobs do not yet import previous DOMINION chat history as Pi messages; they retain host-visible DOMINION session metadata.
- Codex CLI and other non-compatible protocol routes are rejected rather than given a misleading 'success'.
- Live Pi package installation, Rust compilation, e2e tool/approval tests, actual provider cache measurement, exact billing, response streaming UI fidelity and desktop packaging are outstanding.
- Pi has no built-in equivalent of the old host's full budget and journal contracts. The bridge retains DOMINION tool authorization and limits but requires deeper real-world verification.

Status: **native-job path switched in source; full product-wide replacement and verification incomplete**.
