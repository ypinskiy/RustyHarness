# MCP servers

Model Context Protocol servers surface their tools as
`mcp:<server>:<tool>` through the same pipeline as folder tools —
approval, argument validation, truncation, elapsed times, and
version recording (PLAN §3.31).

## Configuring

Settings → MCP, or directly in `config.toml`:

```toml
[mcp.servers.github]
transport = "stdio"
command = "npx"
args = ["-y", "@modelcontextprotocol/server-github"]
enabled = true

[mcp.servers.remote]
transport = "http"
url = "https://example.com/mcp"
headers = { Authorization = "Bearer ..." }
```

## Lifecycle

- Servers connect at **launch**; a server that fails to connect is
  disabled with an error in the MCP tab — the app still starts.
- Changes require a restart (the tab shows the notice).
- Enable/disable is persisted in `config.toml`.
- Global only: no per-project MCP servers in v1.
