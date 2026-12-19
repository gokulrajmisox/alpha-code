<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/brand/logo-dark.svg">
  <img src="assets/brand/logo-light.svg" alt="ALPHA CODE" width="380">
</picture>

**Autonomous Intelligence. Collaborative Engineering.**

A modular Rust multi-agent coding runtime, shared-daemon TUI environment, MCP client/server host, and safety-gated desktop computer-use platform.

[Getting Started](docs/GETTING_STARTED.md) · [Architecture](docs/ARCHITECTURE.md) · [Providers](docs/PROVIDERS.md) · [Security](SECURITY.md) · [Roadmap](ROADMAP.md) · [Contributing](CONTRIBUTING.md)

</div>

---

## Project Identity

| Field | Value |
| --- | --- |
| Project | **ALPHA CODE** |
| CLI binary | `alpha` (workspace package `alpha-code` v`1.10.0`) |
| Primary language | Rust (`edition = "2024"`, `99` workspace members in `Cargo.toml`) |
| Auxiliary packages | TypeScript SDK (`sdk/typescript`), npm binary wrappers (`sdk/npm`), Cloudflare Telemetry Worker (`telemetry-worker`) |
| Root dual license | `MIT OR Apache-2.0` for eligible first-party code — see [Licensing](#licensing) |
| Config directory | `~/.alpha/` (project overrides in `./.alpha/`) |
| Environment prefix | `ALPHA_*` |

> **Repository notice:** This README documents the **actual verified state** of
> the local repository snapshot (no `.git` history is attached, and no live
> badges, star counts, download counters, or release claims are displayed until
> a canonical public repository is published).

---

## Problem Statement & Why ALPHA CODE Exists

Single-turn coding assistants struggle when real engineering tasks span dozens
of files, long-running builds, concurrent background work, multiple AI
providers, and live GUI verification. **ALPHA CODE** addresses this with:

- **One shared Rust daemon, many thin clients:** `alpha serve` keeps provider
  connections, MCP pools, and live sessions resident while TUI, headless, and
  SDK clients attach over Unix sockets or Windows named pipes and survive
  reloads.
- **Bounded multi-agent orchestration:** A versioned DAG (`alpha-plan`),
  adaptive scheduler, role-based coordination (`alpha-swarm-core`), and
  independent quality-gate verification (`quality_engine.rs`).
- **Vendor-neutral provider routing:** Dynamic model discovery with offline
  fallbacks across major hosted and local inference backends.
- **Explicit safety boundaries:** Unsafe OS FFI is isolated inside
  `crates/alpha-sys`, and desktop automation (`crates/alpha-vision`) routes
  both UI and MCP requests through a local `SafetyController` state machine.

---

## Feature Inventory (Verified Against Codebase)

Every capability is classified honestly based on direct source inspection:

| Subsystem / Feature | Status | Details & Code Location |
| --- | --- | --- |
| Single-daemon / multi-client IPC server | **Implemented** | Unix sockets & Windows named pipes, hot-reload handoff (`crates/alpha-app-core/src/server/`, `crates/alpha-transport/`) |
| CLI & interactive TUI (`alpha`, `alpha run`, `alpha replay`, etc.) | **Implemented** | `src/cli/args.rs`, `crates/alpha-tui/`, vendored `vendor/ratatui-alpha/` |
| Provider runtimes & model discovery | **Implemented** | Anthropic, OpenAI/Codex, Gemini, AWS Bedrock (feature `bedrock`, default on), Copilot, OpenRouter, Cursor, Antigravity, Grok-build (`crates/alpha-provider-*`) |
| MCP client (stdio, Streamable HTTP, SSE, OAuth PKCE) | **Implemented** | `crates/alpha-base/src/mcp/`, `alpha mcp list/test/login/logout` |
| Swarm coordination, DAG plan & server engines | **Implemented** | `crates/alpha-swarm-core`, `crates/alpha-plan`, `server/{swarm,orchestrator,comm_engine,collab_engine,quality_engine,resilience}.rs` |
| `alpha-vision` core + safety controller + stdio MCP (`8` `desktop_*` tools) + web UI | **Implemented** | `crates/alpha-vision/` (`#![forbid(unsafe_code)]`), `src/cli/vision.rs` |
| `alpha-vision` Windows desktop backend | **Implemented** | Win32 GDI/DWM capture, ROI, HUD exclusion, `SendInput` (`crates/alpha-vision/src/platform/windows.rs`, `crates/alpha-sys/src/windows_desktop.rs`) |
| `alpha-vision` mock backend & benchmarks | **Implemented** | `crates/alpha-vision/src/platform/mock.rs`, `alpha vision bench` |
| `alpha-vision` Linux X11 backend | **Partially implemented** | Capability reporting implemented; capture/input/enumeration currently return `bail!` (`platform/linux_x11.rs`) |
| `alpha-vision` Linux Wayland backend | **Partially implemented** | Honestly reports `mouse_control = false`, `keyboard_control = false`; portal capture returns `bail!` (`platform/linux_wayland.rs`) |
| `alpha-vision` macOS backend | **Partially implemented** | Capability reporting implemented; capture/input/enumeration currently return `bail!` (`platform/macos.rs`) |
| 9-View TUI Control Center | **Partially implemented** | Renderer (`crates/alpha-tui-render/src/control_center.rs`) and snapshot helper (`crates/alpha-tui/src/tui/control_center.rs`) exist, but key handler maps tabs `1`–`8` only and the overlay is not yet wired into the main TUI event/render loop |
| Harness API bridge & TypeScript SDK | **Implemented (Unix)** | `alpha api-bridge` (`#[cfg(unix)]`), `crates/alpha-harness-api`, `sdk/typescript/` |
| Code Mode QuickJS sandbox (`alpha-codemode`) | **Experimental / Platform-gated** | Embedded `rquickjs`; gated off on FreeBSD and `x86_64-pc-windows-gnullvm` |
| Formal verification models (Kani, TLA+, Lean) | **Implemented** | `verification/` and `.github/workflows/session-formal-verification.yml` |
| Local embeddings (`embeddings` Cargo feature) | **Experimental / Opt-in** | `tract-onnx` + `tokenizers` behind `--features embeddings` |
| Memory graph & MCP skills | **Planned** | Design docs in `docs/plans/MEMORY_GRAPH_PLAN.md` and `docs/plans/MCP_SKILLS_PLAN.md` |
| Cross-device Git worktree sync | **Planned** | Proposal in `docs/proposals/CROSS_DEVICE_WORKTREE_SYNC.md` |
| ALPHA CODE Desktop app | **Not in this repository** | Separate repository per [AGENTS.md](AGENTS.md) |

---

## Architecture Overview

```mermaid
flowchart TB
    subgraph Clients["Clients"]
        TUI["alpha TUI<br/>(crates/alpha-tui)"]
        CLI["Headless / CLI<br/>(src/cli/)"]
        SDK["@alpha-code/sdk<br/>(sdk/typescript)"]
        MCPExt["External MCP Host<br/>(alpha vision mcp)"]
    end

    subgraph Daemon["Shared Daemon (alpha serve)"]
        IPC["IPC Transport<br/>(Unix Socket / Named Pipe)"]
        Server["Session & Swarm Server<br/>(alpha-app-core/src/server)"]
        Orch["Orchestrator / Comm / Collab /<br/>Quality / Resilience Engines"]
        Pool["Shared MCP Pool<br/>(alpha-base/src/mcp)"]
        Tools["Tool Registry<br/>(fs, bash, git, browser, vision, ...)"]
    end

    subgraph Providers["Model & Vision Providers"]
        LLM["Anthropic / OpenAI / Gemini /<br/>Bedrock / Copilot / OpenRouter / ..."]
        Local["Ollama / LM Studio /<br/>OpenAI-compatible"]
    end

    subgraph Boundary["OS & Safety Boundaries"]
        Sys["crates/alpha-sys<br/>(sole unsafe FFI crate)"]
        Safety["alpha-vision SafetyController<br/>(approval + takeover + E-stop)"]
        Store["~/.alpha/ Atomic Storage<br/>(sessions, swarm snapshots, config)"]
    end

    TUI --> IPC
    CLI --> IPC
    SDK --> IPC
    IPC --> Server
    Server --> Orch
    Server --> Pool
    Server --> Tools
    Server --> LLM
    Server --> Local
    Server --> Store
    Tools --> Sys
    MCPExt --> Safety
    Tools --> Safety
    Safety --> Sys
```

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for all 8 architectural diagrams
(system overview, application lifecycle, agent execution, task scheduling,
provider communication, security boundaries, data persistence, and error
handling).

> **Note on existing PNGs:** Legacy raster diagrams under `docs/images/`
> (`high-level.png`, `swarm.png`) still display older pre-rebrand labels and
> are intentionally omitted here until regenerated.

---

## Installation & Quick Start

### Build from Source (Linux / macOS)

```sh
cargo build --locked --release --bin alpha
./target/release/alpha --version
```

### Build from Source (Windows PowerShell)

```powershell
cargo build --config "build.rustc-wrapper=''" --locked --release --bin alpha
.\target\release\alpha.exe --version
```

See [docs/INSTALLATION.md](docs/INSTALLATION.md) and
[docs/WINDOWS.md](docs/WINDOWS.md) for platform prerequisites, optional Nix
shell (`nix develop`), and Cargo feature flags (`pdf`, `bedrock`, `jemalloc`,
`embeddings`).

### First Commands

```sh
# Launch the interactive TUI (starts the shared daemon if needed)
alpha

# Run a single headless prompt
alpha run "Inspect the workspace and summarize failing tests"

# Check provider authentication & configuration offline
alpha provider-doctor <provider> --tier offline

# Manage configured MCP servers
alpha mcp list
alpha mcp test <server-name>

# Inspect ALPHA VISION platform capabilities and safety state
alpha vision status

# Start the ALPHA VISION stdio MCP server (or pass --mock for deterministic testing)
alpha vision mcp

# Launch the ALPHA VISION local web console
alpha vision ui

# Benchmark local desktop capture & safety-gate latency
alpha vision bench --iterations 5
```

Full walkthrough: [docs/GETTING_STARTED.md](docs/GETTING_STARTED.md).

---

## Configuration

- **User config:** `~/.alpha/config.toml`
- **Project-local overrides:** `./.alpha/`
- **MCP servers:** `~/.alpha/mcp.json` or project `.mcp.json`
- **Environment variables:** `ALPHA_*` prefix (e.g., `ALPHA_HOME`, `ALPHA_SERVERLESS`, `ALPHA_NO_TELEMETRY`, `ALPHA_TEST_SESSION=1`)

See [docs/CONFIGURATION.md](docs/CONFIGURATION.md) for the complete reference.

---

## Supported Platforms

| Platform | CLI / Daemon / TUI | `alpha api-bridge` | `alpha-vision` Desktop Backend |
| --- | --- | --- | --- |
| **Linux (`x86_64` / `aarch64`)** | Supported (CI matrix) | Supported (Unix socket) | X11/Wayland backend stubs (`bail!`) |
| **macOS (`x86_64` / `aarch64`)** | Supported (CI matrix) | Supported (Unix socket) | macOS CoreGraphics backend stub (`bail!`) |
| **Windows (`x86_64` / `aarch64`)** | Supported (Windows CI checks) | Not available (`#[cfg(unix)]`) | **Implemented** (Win32 GDI/DWM + `SendInput`) |
| **FreeBSD** | Smoke-tested (`.github/workflows/freebsd-smoke.yml`; `alpha-codemode` gated off) | Unix-gated | Unavailable |

---

## Provider Integrations

Workspace provider crates cover Anthropic Claude, OpenAI / Codex, Google Gemini,
AWS Bedrock, GitHub Copilot, OpenRouter, Cursor, Antigravity, Grok-build, plus
local/self-hosted Ollama, LM Studio, and OpenAI-compatible endpoints. See
[docs/PROVIDERS.md](docs/PROVIDERS.md) and [OAUTH.md](OAUTH.md).

---

## Security Overview

- **Single `unsafe` boundary:** OS FFI lives in `crates/alpha-sys`, enforced by
  `scripts/check_unsafe_budget.py` and workspace Clippy lints.
- **Safety-gated desktop automation:** `alpha-vision` routes UI, agent, and MCP
  actions through `SafetyController` (`IDLE -> OBSERVING -> EXECUTING -> VERIFYING`,
  plus `PAUSED`, `REVIEWING`, `STOPPED`, `FAILED`), automatic pause on physical
  user input, Double-Escape emergency stop, and `PhysicalApprovalToken` checks.
- **Telemetry & privacy:** See [TELEMETRY.md](TELEMETRY.md) and
  `ALPHA_NO_TELEMETRY`.
- **Vulnerability reporting:** Follow [SECURITY.md](SECURITY.md) — never post
  security vulnerabilities in public issues.

See [docs/SECURITY.md](docs/SECURITY.md) for the complete technical threat model
and explicit non-guarantees (such as `SetSessionEnv` being isolation rather than
a sandbox).

---

## Documentation Index

- **Getting Started & Usage:** [GETTING_STARTED.md](docs/GETTING_STARTED.md) · [INSTALLATION.md](docs/INSTALLATION.md) · [CONFIGURATION.md](docs/CONFIGURATION.md) · [TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md) · [FAQ.md](docs/FAQ.md)
- **Architecture & Subsystems:** [ARCHITECTURE.md](docs/ARCHITECTURE.md) · [AGENTS.md](docs/AGENTS.md) · [PROVIDERS.md](docs/PROVIDERS.md) · [MCP.md](docs/MCP.md) · [SECURITY.md](docs/SECURITY.md)
- **Development & Release:** [DEVELOPMENT.md](docs/DEVELOPMENT.md) · [RELEASE_PROCESS.md](docs/RELEASE_PROCESS.md) · [RELEASING.md](RELEASING.md) · [DEPENDENCIES.md](docs/DEPENDENCIES.md)
- **Legal & Compliance:** [LICENSE-MIT](LICENSE-MIT) · [LICENSE-APACHE](LICENSE-APACHE) · [NOTICE](NOTICE) · [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md) · [LICENSE_COMPATIBILITY.md](docs/LICENSE_COMPATIBILITY.md)
- **Community:** [CONTRIBUTING.md](CONTRIBUTING.md) · [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) · [SUPPORT.md](SUPPORT.md) · [ROADMAP.md](ROADMAP.md) · [CHANGELOG.md](CHANGELOG.md) · [AUTHORS.md](AUTHORS.md) · [CONTRIBUTORS.md](CONTRIBUTORS.md)

---

## Licensing

Eligible first-party code authored for **ALPHA CODE** is dual-licensed under
either of:

- **MIT License** ([LICENSE-MIT](LICENSE-MIT)), or
- **Apache License, Version 2.0** ([LICENSE-APACHE](LICENSE-APACHE)),

at your option. ALPHA CODE does **not** use a custom license; both MIT and
Apache-2.0 are standard OSI-approved open-source licenses.

**Important scope & preservation notes:**

- Existing components that already declare **`MIT`** independently
  (`crates/alpha-vision`, `crates/alpha-gpui-components`, `sdk/typescript`,
  `sdk/npm/*`, `packaging/crates-io-placeholder`) remain under `MIT`—their
  existing license metadata has **not** been overwritten.
- Vendored crates under `vendor/` (`mermaid-rs-renderer`, `ratatui-alpha`,
  `agentgrep`) remain under their respective upstream MIT licenses and
  copyright notices.
- Because this snapshot has no `.git` history and contains mixed-provenance
  identifiers on disk, per-file copyright verification is required before
  applying dual-license SPDX headers across existing source files. See
  [docs/LICENSE_COMPATIBILITY.md](docs/LICENSE_COMPATIBILITY.md),
  [NOTICE](NOTICE), and [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).

---

## Attribution

See [AUTHORS.md](AUTHORS.md) and [NOTICE](NOTICE) for verified authorship and
preserved upstream notices. No contributor history, commit counts, stars, or
release metrics have been fabricated.
