# Super MCP Router

The plugin catalog exposes the official `super-mcp-router@2.9.4` package. Install it from the MCP catalog; the connection is enabled immediately.

When Dominion discovers or invokes Super MCP, it writes a profile-local config under the configured data directory at `super-mcp/` from the other currently enabled MCP connections. Disabled connections and other Super MCP instances are excluded. Changes to MCP records invalidate discovery so the next request regenerates the config.

Vault-backed HTTP tokens and stdio environment values are injected into the Super MCP process environment. The generated config contains variable references instead of those values. Dominion blocks Super MCP's BM25 `search_tools`; use Dominion's own tool discovery, then call Super MCP's package/detail/use tools.

The package requires Node.js 20.19 or newer. It is version-pinned to the current upstream release instead of resolving `latest` at install time.
