# DOMINION GitHub account connection

## Account flow

Open **Connections → Connect accounts (계정 연결)** and connect **GitHub**.
DOMINION opens an authorization window and stores the grant in its local
encrypted vault. Reconnect and disconnect actions appear in the same panel.

If a GitHub OAuth app has not been configured, the **GitHub CLI** browser
authentication path is offered. GitHub OAuth app settings remain available
inside that single panel, rather than on duplicated settings screens.

To configure a GitHub OAuth app, register callback
`http://127.0.0.1:4317/api/oauth/github/callback` and provide
`DOMINION_GITHUB_CLIENT_ID` and `DOMINION_GITHUB_CLIENT_SECRET`
as backend runtime credentials. Set the callback port accordingly if
`DOMINION_PORT` changes. Never place a confidential client secret in the
React build or a publicly downloadable desktop executable.

Supported grant: `repo read:user user:email`, for repository discovery,
file reading, approval-gated edits and commit verification.

## Cloud Google sign-in is a separate feature

The old native Google account connection requested only `openid email profile`
and supplied no Drive/Gmail/Docs/Sheets actions, so its redundant provider
and login controls were removed. **DOMINION Cloud Google sign-in** for model
access and subscriptions continues through the separate Cloudflare gateway.

## Pinned essentials, standard marketplaces and AI trends

**설정 > 연결** opens with the pinned **필수 연동** strip. Each card reads the
route that owns the thing: GitHub from `/api/oauth/providers` and
`/api/oauth/connections`, Google (Gmail/Drive/Calendar), Notion and Slack from
the MCP servers saved at `/api/mcp`, and the browser from the built-in
`browser_control` tool at `/api/tools`. GitHub opens its account sign-in
directly; the other service cards open the MCP marketplace with the right
search already filled in. The strip is status only and never installs on its
own.

**MCP 마켓** also reads standard Claude Code / OpenAI Codex marketplace
manifests: `GET /api/market/manifests?source=owner/repo` (or a GitHub tree URL,
a raw manifest URL, or a direct `marketplace.json` URL). It looks for
`.claude-plugin/marketplace.json`, `marketplace.json`,
`.claude-plugin/plugin.json` and `plugin.json`, resolves relative,
`github`/`git`/`git-subdir` and HTTPS plugin sources, and shows each plugin's
skills, commands, agents and MCP declarations before installation.
`POST /api/market/install` with `{repo, path, ref}` clones that repository at
the declared ref and imports every `SKILL.md` bundle under the plugin folder as
a DOMINION skill. A marketplace entry that ships only commands or agents has no
`SKILL.md`, and the response says so instead of pretending it installed.

**AI 트렌드** is a tab inside **설정 > 연결**. `GET /api/market/ai-trends`
proxies the curated Korean feed at `https://dominionai.kr/data/ai-trends.json`,
caches it for ten minutes, and returns the previous copy marked `stale: true`
when the origin is slow, so CORS and origin failures never blank the tab.
Repository cards install through the same `POST /api/market/install` skill
import.
