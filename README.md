# DOMINION branch4 — Stock DeepSeek Harness

Official DeepSeek AI source, frontend and backend together:
- Release: dsh-v0.2.3-alpha.4
- Upstream commit: da0d9842537f4ce472691d53ad9467eaa5a0b0a8
- Exact imported Git tree: 7af730822488501dfada892ac749a314c2ee5547
- Original source: [deepseek/](deepseek/)
- Original GUI: [Web](deepseek/apps/web/) and [Desktop](deepseek/apps/desktop/)
- Original license: [MIT](deepseek/LICENSE), [third-party notices](deepseek/THIRD_PARTY_NOTICES.md)

All prior branch4 implementation has been removed from the active tree. Git history is retained; no local user data is deleted.
No branch2 GUI, custom harness, bridge, or engine is used.

## Run the official source

Node.js 24.22.3+ in the 24.x line or 26.13.1+, pnpm 11.28.5.
Review [upstream safety notice](deepseek/SAFETY.md).

```sh
cd deepseek
corepack enable
corepack prepare pnpm@11.28.5 --activate
pnpm install
pnpm run build
pnpm dsh web
```

The official Web GUI is served at http://127.0.0.1:3080 by default.
Desktop instructions are in the upstream development guide.
Developer preview; actual build, model authentication and OS-level execution not verified by this import.
