# Model Context Protocol (MCP)

ALPHA CODE acts as both an **MCP client** (consuming external stdio,
Streamable HTTP, and legacy SSE servers) and a **native stdio MCP server** for
desktop automation via `alpha vision mcp`.

For remote HTTP/SSE details and OAuth/PKCE walkthroughs, see
[MCP_REMOTE.md](MCP_REMOTE.md).

## 1. Consuming MCP Servers (Client)

Implemented under `crates/alpha-base/src/mcp/`:
- `protocol.rs` — JSON-RPC 2.0 MCP message types
- `client.rs` & `client/shared_stdio.rs` — stdio transport (with stateless helper sharing on Unix)
- `remote.rs` — Streamable HTTP (`http` / `streamable-http`) and legacy HTTP+SSE (`sse`)
- `oauth.rs` — OAuth discovery, PKCE authorization code flow, loopback callback
- `pool.rs` & `manager.rs` — shared connection pool across daemon sessions
- `discovery.rs`, `schema_cache.rs`, `budget.rs` — on-demand tool discovery and token-budget control

### Configuration (`~/.alpha/mcp.json` or `./.mcp.json`)

```json
{
  "mcpServers": {
    "example-stdio": {
      "command": "node",
      "args": ["server.js"],
      "env": {
        "API_TOKEN": "${API_TOKEN}"
      }
    },
    "example-remote": {
      "type": "http",
      "url": "https://mcp.example.com/mcp",
      "headers": {
        "Authorization": "Bearer ${MCP_TOKEN}"
      }
    }
  }
}
```

### CLI Management Commands

```sh
alpha mcp list
alpha mcp test <server-name>
alpha mcp login <server-name>
alpha mcp login <server-name> --no-browser
alpha mcp logout <server-name>
```

### On-Demand Tool Loading

To avoid injecting every MCP tool schema into every model request:

```toml
# ~/.alpha/config.toml
[tools]
mcp_tools = "on-demand"
```

Or pass `--mcp-tools on-demand` for a single session.

## 2. Exposing ALPHA VISION as an MCP Server

`alpha vision mcp` runs a native JSON-RPC 2.0 stdio MCP server
(`crates/alpha-vision/src/mcp_server.rs`). Pass `--mock` to test deterministically
without a live OS display backend.

Exposed tools (all routed through `SafetyController`):

| Tool | Purpose |
| --- | --- |
| `desktop_observe` | Capture monitor/window/ROI frame with privacy redaction |
| `desktop_act` | Execute safety-gated mouse, keyboard, scroll, drag, or focus action |
| `desktop_get_windows` | List visible desktop windows and geometry |
| `desktop_get_session_status` | Read safety state, lease, provider disclosure, and capabilities |
| `desktop_pause` | Pause active desktop automation session |
| `desktop_resume` | Resume a paused session (when safe) |
| `desktop_stop` | Emergency-stop and release held inputs |
| `desktop_annotate` | Annotate observations / session context |

## Security Reminder

- Local stdio MCP servers run with your OS user privileges—only configure
  servers you trust.
- Remote MCP servers receive data according to your configured URLs and
  headers; never commit hardcoded tokens to `.mcp.json`.
- `desktop_act` cannot bypass `SafetyController` physical confirmation tokens
  for destructive actions.
