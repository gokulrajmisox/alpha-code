# Configuration

ALPHA CODE loads configuration from `~/.alpha/config.toml`, optional
project-local overrides in `./.alpha/`, and `ALPHA_*` environment variables
resolved through the in-process overlay in `crates/alpha-env`.

## Configuration Files

| Path | Purpose |
| --- | --- |
| `~/.alpha/config.toml` | Primary user configuration (`alpha-config-types`) |
| `./.alpha/` | Project-local overrides and skills |
| `~/.alpha/mcp.json` | User-global MCP server definitions |
| `./.mcp.json` | Project-local MCP server definitions |
| `~/.alpha/servers.json` | Active local daemon socket/pipe registry |
| `~/.alpha/state/swarm/<id>.json` | Durable swarm plan/member snapshots |

> Never commit API keys, OAuth tokens, or real `~/.alpha/` credential files.
> Reference secrets using `${VARIABLE}` or `${VARIABLE:-default}` expansion in
> MCP configs (see [MCP.md](MCP.md)).

## Key Environment Variables

| Variable | Effect |
| --- | --- |
| `ALPHA_HOME` | Override the `~/.alpha/` state and configuration root |
| `ALPHA_TEST_SESSION=1` | Isolate synthetic/benchmark sessions from user history |
| `ALPHA_NO_TELEMETRY` | Disable telemetry emission (see [../TELEMETRY.md](../TELEMETRY.md)) |
| `ALPHA_SERVERLESS` | Enable/control serverless runtime mode |
| `ALPHA_GATEWAY_BIND` | Bind address for `alpha server serverless-gateway` (default `0.0.0.0:8788`) |
| `ALPHA_GATEWAY_STORAGE_ROOT` | Per-tenant storage root for serverless gateway (default `/var/lib/alpha-serverless`) |
| `ALPHA_AUTH_PROXY_URL` | Out-of-process Auth Proxy URL (default `http://127.0.0.1:8787`) |
| `ALPHA_EXEC_ENV_NAME` | Environment label reported by `alpha server exec-worker` |
| `ALPHA_CLOUD_HOST` | Default SSH alias for `alpha cloud` commands |
| `ALPHA_GLIBC_ARENA_MAX` | Linux glibc allocator arena limit (default `4`, non-jemalloc builds) |
| `ALPHA_GLIBC_MMAP_THRESHOLD` | Linux glibc mmap threshold in bytes (default `262144`) |
| `ALPHA_PARALLEL_FRONTEND=0` | Keep wrapper script but disable `-Zthreads` in `scripts/rustc-parallel-frontend` |
| `ALPHA_SWARM_IDLE_WORKER_REAP_SECS` | Idle spawned worker reap timeout |
| `CARGO_BUILD_RUSTC_WRAPPER=""` | Disable POSIX rustc wrapper (required on native Windows) |

## Selected `config.toml` Sections

### On-Demand MCP Tool Discovery

Keep individual MCP tool schemas out of provider prompts until searched:

```toml
[tools]
mcp_tools = "on-demand"
```

Override per session with `--mcp-tools on-demand`.

### Agent & Swarm Runtime Knobs

`crates/alpha-app-core/src/server/orchestrator.rs` reads fields from
`config.agents`, including:

- `swarm_stall_after_secs`
- `swarm_default_task_timeout_secs`
- `swarm_idle_reap_after_secs`
- `swarm_max_delegation_depth`
- `swarm_max_children_per_agent`
- `swarm_max_concurrent_agents`
- `swarm_default_token_budget`

## Session Subprocess Environment (`SetSessionEnv`)

API/SDK clients can set per-session subprocess environment overrides (and
`HTTP_PROXY` / `HTTPS_PROXY` / `ALL_PROXY` / `NO_PROXY` proxy routing for
`webfetch` and `websearch`). Keys starting with `ALPHA_*` are reserved.

Overrides are **ephemeral** (lost on daemon restart/reload) and represent
environment isolation, **not** a security sandbox or secret-redaction layer.
See [HARNESS.md](HARNESS.md) for exact semantics.

## Related Docs

- [../OAUTH.md](../OAUTH.md) — provider login and credentials
- [../TELEMETRY.md](../TELEMETRY.md) — telemetry payload fields and opt-out
- [TUI_COLOR_CONFIGURATION.md](TUI_COLOR_CONFIGURATION.md) — terminal theming
- [SYSTEM_PROMPT_CONFIG.md](SYSTEM_PROMPT_CONFIG.md) — prompt customization
