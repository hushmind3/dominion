# Current Branch Token Comparison — 2026-11-29

## Method

The four current branch binaries were built from their working trees and started on isolated local ports with cloned, sanitized runtime databases. Each clone retained only the OpenCode Go provider credential and routing metadata; memories, conversations, personas, and unrelated credentials were removed. All calls used OpenCode Go `beam-free`; the ten private prompts are the same prompts in `dominion-token-benchmark-controlled-20261129.json`. Each private prompt used a fresh session, no agent, tools disabled, and auto-learning disabled. The room test used nine synthetic agents with short role prompts, one discussion round, `maxTurns=10`, no tools, and three identical owner prompts. Usage came from each engine's persisted session usage endpoint; every reported call was exact (`estimatedCalls=0`).

This was one run per branch. Completion lengths and provider cache behavior vary by model response, so raw total-token rankings are evidence for this run, not a stable causal estimate. Group orchestration did not produce an identical number of assistant replies in all branches; that difference is recorded rather than normalized away. Provider cache telemetry was unavailable or incomplete on some branches.

## Measured usage

| Branch | Private 10 chats: prompt | completion | total | cached prompt | Group: prompt | completion | total | calls / assistant replies |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| B1 | 2,383 | 3,430 | **5,813** | 1,152 | 37,551 | 14,721 | 52,272 | 30 / 30 |
| B2 | **1,894** | 4,529 | 6,423 | 640 | 45,937 | 11,297 | 57,234 | 27 / 27 |
| B3 | 3,164 | 4,640 | 7,804 | 0 | 52,064 | 12,050 | 64,114 | 29 / 29 |
| B4 | 2,383 | 4,108 | 6,491 | **1,728** | **36,739** | 12,976 | **49,715** | 29 / 29 |

All usage totals above are provider-reported, not locally estimated. Group turn counts were B1 10+10+10, B2 9+9+9, B3 10+10+9, and B4 9+10+10. B1 therefore used more group replies than B2 while still reporting fewer total tokens. B4 had the lowest group prompt and total tokens in this run. B2 had the lowest private prompt tokens; B1 had the lowest private total tokens. These results do not establish a universal winner because output length and group turn count differed.

## Reading the result

- For prompt/context overhead, compare prompt tokens: B2 was lowest in private chat; B1 and B4 were lowest in the group run, with B4 slightly lower.
- For delivered work, compare replies and task quality as well as tokens. This test did not score answer quality, and the extra group turn on some branches makes raw group totals non-equivalent.
- Cache token reporting is not consistently available across all branches. Do not infer cache misses from missing/zero fields.
- The memory embedding retrieval experiment is separate: see `MEMORY-EMBEDDING-BENCHMARK-2026-11-29.md`.
