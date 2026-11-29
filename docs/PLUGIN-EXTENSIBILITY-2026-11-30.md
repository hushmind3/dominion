# DOMINION branch3 — replaceable plugin & SDK app architecture

**2026-11-30**, `branch3`. This document describes **implemented integration seams**. It does not claim that branch4's package runner or every Claude-specific plugin format already runs in branch3.

## Frontend composition

- `web/src/pages/extensions/PluginCatalog.tsx` is the small controller: selection, filters, refresh and operation dispatch.
- `catalog/types.ts` owns the catalog card model used across the UI. The source-specific HTTP responses are not passed directly to presentation components.
- `catalog/sourceAdapters.ts` normalizes installed OpenClaw plugins, MCP connections, SDK apps, channels and native capabilities into one card model. To add a family, add its typed source fetch to `usePluginDirectory.ts` and its projector to `catalogSourceAdapters`.
- `catalog/installAdapters.ts` selects the real installation/connection operation **by family**. It retains the actual `/api/mcp` write, post-registration tool discovery and OpenClaw install receipt. A new package type gets its own adapter and operation contract; no conditional is added to the catalog screen.
- `catalog/PluginSurfaces.tsx` registers individual detail/settings renderers for host, native accounts, MCP, SDK apps and native services. This preserves the existing settings flows; new types add an adapter.
- `catalog/PluginDetails.tsx`, `PluginCards.tsx`, `InstallProgress.tsx`, `PluginAdministration.tsx` own independent presentations; same global design tokens/Tailwind 4.
- `SdkExtensionsPanel.tsx` composes five separately mounted SDK app controls, each in `sdk-apps/`: scoped credentials, real SDK run history and approvals, external connection test, package/process management and owner-reviewed task requests. `sdk-apps/contracts.ts` defines the shared registration/grant types. Native SDK refusal uses the exact run-scoped denial endpoint.

## Backend composition

`src/api/routes/integrations.rs` declares independent `IntegrationAdapter` router functions (no second web server):

| Adapter | Route module | Existing runtime implementation |
|---|---|---|
| SDK applications | `integrations/sdk_apps.rs` | registration, scoped grant/requests and managed native process |
| OpenClaw | `integrations/openclaw.rs` | official plugin host and catalog |
| Managed plugins | `integrations/managed_plugins.rs` | install, bridge, tools, update, rollback |
| Built-in services | `integrations/services.rs` | tools, browser, native service metadata |
| Communications | `integrations/communications.rs` | MCP discovery, channels and webhooks |

These are **router adapters** to existing independently owned product handlers. A new package transport introduces its own Rust manager, route module, package validation and tool execution gate; it must not assume that routing alone makes native execution secure.

## branch4 package import guide

The branch4 `dominion.extension.v1` package manifest (fields `sdkVersion`, `runtime`, `artifact`, `tools`) is **not** the branch3 external SDK app registration manifest (`schemaVersion`). Treat it as a distinct extension family, not as an SDK app or MCP record. The target wiring is:

1. Bring over and adapt the versioned package manifest/runner and its OS/digest policy, preserving exact artifact identities, approval and tool visibility checks.
2. Register its Rust API router as another `IntegrationAdapter`; expose actual installed-package cards through a `catalogSourceAdapters` contributor.
3. Provide a distinct `pluginInstallAdapters` operation for the new package and a `PluginSurfaceAdapter` for configuration, enable/disable and observed receipts.
4. Connect qualified tool names to the **existing** model/tool authority boundary, not another model iteration loop; test cancellation, permissions, stale revision rejection and receipts.
5. Preserve route-contract scans, Rust product tests and Chromium UI regression. Do not claim live Claude/OpenClaw SDK authentication based on fixture-only tests.

## Scope

This change is a structural extension seam plus real existing behavior preservation. **No arbitrary branch4 plugin is installed or executed by this refactor.** Dynamic library hot-loading, signed third-party manifests, native OS isolation and branch4 package protocol support require explicit implementations before labeling them available.
