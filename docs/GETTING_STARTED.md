# Getting Started

This guide walks you through building **ALPHA CODE**, running your first
session, checking a provider, connecting an MCP server, and exercising
`alpha vision`.

## 1. Build the Binary

Follow [INSTALLATION.md](INSTALLATION.md) for platform prerequisites. From the
repository root:

**Linux / macOS:**

```sh
cargo build --locked --release --bin alpha
./target/release/alpha --version
```

**Windows (PowerShell):**

```powershell
cargo build --config "build.rustc-wrapper=''" --locked --release --bin alpha
.\target\release\alpha.exe --version
```

## 2. Configure a Provider

Either sign in interactively or supply credentials through environment variables
(see [PROVIDERS.md](PROVIDERS.md) and [../OAUTH.md](../OAUTH.md)):

```sh
# Interactive login menu
alpha login

# Verify a provider configuration offline (no spend)
alpha provider-doctor openai --tier offline
```

For local inference with Ollama, ensure Ollama is running locally and select
the local provider in your configuration (see [CONFIGURATION.md](CONFIGURATION.md)).

## 3. Launch the Interactive TUI or Run Headless

```sh
# Interactive TUI (spawns the shared daemon automatically if absent)
alpha

# One-shot headless prompt
alpha run "Summarize the workspace layout and check Cargo.toml lints"
```

When running synthetic tests or benchmarks, isolate state so your real session
history stays clean:

```sh
export ALPHA_HOME="$(mktemp -d)"
export TMPDIR="$(mktemp -d)"
export ALPHA_TEST_SESSION=1
alpha run --no-update --socket "$TMPDIR/alpha.sock" "Hello"
```

## 4. Explore MCP & ALPHA VISION

```sh
# List and test configured MCP servers
alpha mcp list
alpha mcp test <server-name>

# Inspect desktop capability reporting and safety state
alpha vision status

# Run the stdio MCP desktop server using the deterministic mock backend
alpha vision mcp --mock

# Benchmark local capture and safety-gate latency (live backend on Windows)
alpha vision bench --iterations 5
```

> **Platform note:** On Linux X11, Linux Wayland, and macOS, `alpha-vision`
> platform backends are currently capability-reporting stubs (`bail!` on live
> capture/input). Use `--mock` for non-Windows testing.

## 5. Next Steps

- [CONFIGURATION.md](CONFIGURATION.md) — config files and `ALPHA_*` variables
- [ARCHITECTURE.md](ARCHITECTURE.md) — runtime internals and diagrams
- [AGENTS.md](AGENTS.md) — swarm orchestration and verification
- [TROUBLESHOOTING.md](TROUBLESHOOTING.md) — common fixes
