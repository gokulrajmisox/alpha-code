<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/brand/logo-dark.svg">
  <img src="assets/brand/logo-light.svg" alt="ALPHA CODE" width="380">
</picture>

**Autonomous Intelligence. Collaborative Engineering.**

A modular Rust multi-agent coding runtime, shared-daemon TUI environment, MCP client/server host, and safety-gated desktop computer-use platform.

[Download (Windows)](https://github.com/gokulrajmisox/alpha-code/releases/latest) · [Getting Started](docs/GETTING_STARTED.md) · [Architecture](docs/ARCHITECTURE.md) · [Providers](docs/PROVIDERS.md) · [Security](SECURITY.md) · [Roadmap](ROADMAP.md) · [Contributing](CONTRIBUTING.md)

</div>

---

## Download & Run (Windows x64)

No Rust or Node.js installation is required to run **ALPHA CODE Desktop** on Windows 10/11:

1. **Download** [`alpha-code-desktop-windows-x64.zip`](https://github.com/gokulrajmisox/alpha-code/releases/latest) from the latest GitHub Release.
2. **Extract** the entire ZIP to a folder (keep `alpha-code-desktop.exe` and `WebView2Loader.dll` in the same folder).
3. **Run** `alpha-code-desktop.exe`.

> **Windows SmartScreen:** Because the binary is unsigned, Windows may show *"Windows protected your PC"*. Click **More info → Run anyway** if you downloaded it directly from this repository's official [Releases](https://github.com/gokulrajmisox/alpha-code/releases) page.

### Quick Requirements & Optional Integrations

- **OS:** Windows 10 or Windows 11 (64-bit) with [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/en-us/microsoft-edge/webview2/) (pre-installed on Windows 11).
- **Verify integrity (optional):** Compare against `SHA256SUMS.txt` attached to the release:
  ```powershell
  Get-FileHash .\alpha-code-desktop-windows-x64.zip -Algorithm SHA256
  ```
- **Connect AI providers (optional):** Configure API keys in **Settings → Models & CLI**, run local models via **Ollama** (`http://localhost:11434`), or sign in with supported CLI integrations (`ChatGPT CLI`, `Antigravity CLI`, `Claude CLI`, `GitHub Copilot`).
- **Safety defaults:** Desktop launches in **`Ask Before Actions`** least-privilege mode with immutable baseline protections (`FG-P001`–`FG-P008`). `Full Control` requires explicit user confirmation.

### What's New in Desktop `v0.3.0-desktop`

- **Isolated Per-Chat Workspaces & Memory:** Every new conversation automatically provisions its own isolated workspace under `~/.alpha/Alpha Projects/Chat NNN - <Title>/` (`conversation.json`, `memory.json`, `files/`, `artifacts/`, `history/`), with a clickable Explorer breadcrumb and explicit **Link project** / **Unlink** opt-in for shared Git repositories.
- **Live Step Execution & Clean Chat UX:** Collapsible Antigravity 2.0 / Claude Code-style step cards with running/success/error icons, expandable details, and in-flight cancel (`×`), plus compact collapsible code reference cards with **Open in Editor** and **Copy**.
- **Dedicated 5-Tab Right-Side Editor:** `Files`, `Code` (line numbers, syntax toggle, in-file search, `Ctrl+S`), `Diff` (`This Chat` vs `Repo Git`), `Preview` (sandboxed HTML/SVG/`localhost`), and `Terminal`, plus `Memory`, `Task`, `Swarm`, `Workflow`, and `Logs`.
- **Native GitHub OAuth & Git Workspace:** Dedicated **GitHub & Git** sidebar view (`Overview`, `Repositories`, `Changes`, `Commits`, `Pull Requests`, `Issues`) with zero-PAT browser OAuth (`gh auth login --web`), optional Windows Credential Manager Device Flow, safe argument-based Git operations, branch management, and PR/Issue workflows.
- **Universal Native CLI Provider Runtime:** Auto-discovery and native streaming adapters for **Kilo Code** (`kilo acp`), **Kimi Code** (`kimi acp`), **Kiro CLI**, **Antigravity CLI**, **GitHub Copilot**, **OpenCode**, and **ChatGPT/Codex CLI** inside one unified per-chat model picker.
- **Alpha Vision 2.0 + Live Mic & Captions:** Native Windows DXGI Desktop Duplication (2–5 FPS adaptive, zero disk writes, GDI/DWM fallback), click-through translucent blue-glass perimeter overlay with `WDA_EXCLUDEFROMCAPTURE`, dynamic hit-tested floating control pill (`Mic`, `CC`, `Mute`, `Stop`), spring-animated AI cursor, RAII Double-Escape emergency stop, and local-first `cpal` + `VadDetector` + zero-retention `whisper-cli` live captions (`voice://caption`).

### Build from Source (Open-Source Contributors)

```powershell
# 1. Clone the repository
git clone https://github.com/gokulrajmisox/alpha-code.git
cd alpha-code

# 2. Build the Rust CLI & shared daemon (`alpha.exe`)
cargo build --release --bin alpha

# 3. Build the Desktop frontend (React 19 + TypeScript + Vite)
cd desktop
npm install
npm run typecheck
npm run build

# 4. Build the Tauri 2 Desktop release executable
cd ..
cargo build --release --manifest-path desktop/src-tauri/Cargo.toml --features tauri/custom-protocol
# Output: desktop/src-tauri/target/release/alpha-code-desktop.exe
```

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
> the ALPHA CODE repository, including the Rust CLI/daemon/TUI, the monochrome
> Tauri 2 + React 19 **ALPHA CODE Desktop** application, embedded **ALPHA VISION**,
> and the unified local-first **Voice Engine**.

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
| ALPHA CODE Desktop app (Monochrome UI) | **Implemented** | Tauri 2 + React 19 + TypeScript + Geist Sans/Mono monochrome shell with floating dual-brand header (**ALPHA CODE** / **ALPHA VISION**), rebuilt chat composer w/ code cards & image paste (`desktop/`) |
| Deterministic SQLite v3 Agent Harness | **Implemented** | Authoritative execution lifecycle, bounded loops, retries, cancellation tree, immutable terminal states, and startup reconciliation (`crates/alpha-memory/src/executions.rs`, `desktop/src-tauri/src/execution_harness.rs`) |
| Embedded ALPHA VISION (4 Modes + Command Bar) | **Implemented** | Embedded `Arc<AlphaVisionRuntime>`, change-gated capture w/ DPI metadata, `Guide` / `Dry Run` / `Act` / `Background` (honest availability disclosure), `Take Control`, `Esc` emergency stop, and floating command bar `Ctrl+Shift+Space` (`desktop/src-tauri/src/vision_bridge.rs`, `crates/alpha-vision/`) |
| Unified Local-First Voice Engine | **Implemented** | Native `cpal` 16 kHz PCM16 capture (bounded 60 s), RMS `VadDetector`, zero-retention `whisper-cli` / privacy-gated HTTP STT, interruptible Windows SAPI / Piper TTS, Push-to-Talk (`Ctrl+Alt+Space`), opt-in local wake word, and 9-category intent routing (`desktop/src-tauri/src/{voice_engine,voice_intent}.rs`) |
| ALPHA MEMORY & Product Engine | **Implemented** | SQLite FTS5 + hybrid semantic search + exclusion rules (`crates/alpha-memory/`) and grounded repository roadmap / release evaluation (`crates/alpha-product/`) |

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

### ALPHA CODE Desktop (Tauri 2 + React 19)

```powershell
# Typecheck and build the monochrome React frontend
cd desktop
npm run typecheck
npm run build

# Build the native Windows release binary (embedded ALPHA VISION + Voice)
cd ..
cargo build --offline --release --config "build.rustc-wrapper=''" --manifest-path desktop/src-tauri/Cargo.toml --features tauri/custom-protocol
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

Workspace provider crates and the Desktop provider registry cover OpenAI / Codex,
Anthropic Claude, Google Gemini, DeepSeek, Mistral, OpenRouter, Groq, Together AI,
Fireworks AI, **Hugging Face Inference** (with live `/v1/models` capability & pricing
discovery), **Z.AI GLM**, **NaraRouter**, AWS Bedrock, GitHub Copilot, Cursor,
Antigravity, Grok-build, plus local/self-hosted Ollama, LM Studio, and custom
OpenAI-compatible endpoints. See [docs/PROVIDERS.md](docs/PROVIDERS.md) and
[OAUTH.md](OAUTH.md).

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
- **Desktop Redesign & Agent Harness:** [REDESIGN_IMPLEMENTATION_REPORT.md](docs/REDESIGN_IMPLEMENTATION_REPORT.md) · [UX_TEST_REPORT.md](docs/UX_TEST_REPORT.md) · [AGENT_HARNESS_ARCHITECTURE.md](docs/AGENT_HARNESS_ARCHITECTURE.md) · [EXECUTION_LIFECYCLE.md](docs/EXECUTION_LIFECYCLE.md) · [PROVIDER_ADAPTERS.md](docs/PROVIDER_ADAPTERS.md)
- **ALPHA VISION:** [ALPHA_VISION_ARCHITECTURE.md](docs/ALPHA_VISION_ARCHITECTURE.md) · [ALPHA_VISION_UX.md](docs/ALPHA_VISION_UX.md) · [DESKTOP_AUTOMATION_SAFETY.md](docs/DESKTOP_AUTOMATION_SAFETY.md) · [ALPHA_VISION_OPEN_SOURCE_RESEARCH.md](docs/ALPHA_VISION_OPEN_SOURCE_RESEARCH.md) · [OPEN_SOURCE_ATTRIBUTION.md](docs/OPEN_SOURCE_ATTRIBUTION.md)
- **Voice System:** [VOICE_SYSTEM_AUDIT.md](docs/VOICE_SYSTEM_AUDIT.md) · [VOICE_SYSTEM_ARCHITECTURE.md](docs/VOICE_SYSTEM_ARCHITECTURE.md) · [VOICE_COMMAND_REFERENCE.md](docs/VOICE_COMMAND_REFERENCE.md) · [VOICE_PRIVACY_AND_SECURITY.md](docs/VOICE_PRIVACY_AND_SECURITY.md) · [VOICE_SETUP_GUIDE.md](docs/VOICE_SETUP_GUIDE.md) · [VOICE_TEST_REPORT.md](docs/VOICE_TEST_REPORT.md)
- **Development & Release:** [DEVELOPMENT.md](docs/DEVELOPMENT.md) · [RELEASE_PROCESS.md](docs/RELEASE_PROCESS.md) · [RELEASING.md](RELEASING.md) · [DEPENDENCIES.md](docs/DEPENDENCIES.md)
- **Legal & Compliance:** [LICENSE-MIT](LICENSE-MIT) · [LICENSE-APACHE](LICENSE-APACHE) · [NOTICE](NOTICE) · [LICENSE_COMPATIBILITY.md](docs/LICENSE_COMPATIBILITY.md)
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
  [docs/LICENSE_COMPATIBILITY.md](docs/LICENSE_COMPATIBILITY.md) and
  [NOTICE](NOTICE).

---

## Attribution

See [AUTHORS.md](AUTHORS.md) and [NOTICE](NOTICE) for verified authorship and
preserved upstream notices. No contributor history, commit counts, stars, or
release metrics have been fabricated.
