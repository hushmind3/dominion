---
description: Full implementation workflow - scout gathers context, planner creates plan, worker implements
---
Use the official Pi subagent tool with agentScope: "project" and the chain parameter to execute this workflow.
Use the current model for each subagent (project profiles deliberately have no model override).
If the extension or project agents are unavailable, report that clearly; do not pretend delegation happened.

1. First, use the "scout" agent to find all code relevant to: $@
2. Then, use the "planner" agent to create an implementation plan for "$@" using the context from the previous step (use {previous} placeholder)
3. Finally, use the "worker" agent to implement the plan from the previous step (use {previous} placeholder)

Execute this as a chain, passing output between steps via {previous}.
