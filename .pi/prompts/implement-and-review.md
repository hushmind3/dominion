---
description: Worker implements, reviewer reviews, worker applies feedback
---
Use the official Pi subagent tool with agentScope: "project" and the chain parameter to execute this workflow.
Use the current model for each subagent (project profiles deliberately have no model override).
If the extension or project agents are unavailable, report that clearly; do not pretend delegation happened.

1. First, use the "worker" agent to implement: $@
2. Then, use the "reviewer" agent to review the implementation from the previous step (use {previous} placeholder)
3. Finally, use the "worker" agent to apply the feedback from the review (use {previous} placeholder)

Execute this as a chain, passing output between steps via {previous}.
