# Removed frontend code (quarantine)

Files moved here instead of being deleted during the frontend consistency
refactor (2026-12-14). Nothing in the app imports from this folder.
Delete this folder in one cleanup once the refactor is confirmed good.

- `services/dominion-cloud/` and `services/voice-agent/` quarantined 2026-12-14: no external references in code, config, docs, workflows, or scripts (the live `dominion-cloud` Worker is `cloud/`).
