# Roadmap

This roadmap reflects the verified state of the codebase as of workspace version
`1.10.0`. Every item distinguishes shipped capabilities from partially wired
modules, experimental features, and forward-looking plans. See
[`docs/plans/`](docs/plans/) and [`docs/proposals/`](docs/proposals/) for
detailed design documents.

## Completed (Implemented in Current Snapshot)

- **Multi-Client Daemon & Local IPC (`crates/alpha-app-core/src/server/`, `crates/alpha-transport/`)** — single daemon serving concurrent TUI, headless, and SDK clients over Unix sockets or Windows named pipes, with reload recovery and session leasing.
- **Rust Workspace Modularization (`Cargo.toml`)** — 99 workspace members splitting core types, provider runtimes, transport, storage, TUI rendering, and `alpha-sys` OS FFI isolation.
- **Multi-Provider Runtime & Dynamic Model Discovery (`crates/alpha-provider-*`)** — Anthropic, OpenAI/Codex, Google Gemini, AWS Bedrock (feature-gated, default on), GitHub Copilot, OpenRouter, Cursor, Antigravity, Grok-build, and OpenAI-compatible endpoints with catalog refresh and `alpha provider-doctor`.
- **MCP Client (`crates/alpha-base/src/mcp/`)** — stdio, Streamable HTTP, and legacy SSE transports, on-demand tool discovery, schema caching, and OAuth/PKCE login (`alpha mcp login`).
- **Swarm Core & Server Bridges (`crates/alpha-swarm-core/`, `crates/alpha-plan/`, `crates/alpha-app-core/src/server/`)** — `VersionedPlan` DAG validation, `AdaptiveScheduler`, `SwarmCommHub`, `AgentSupervisor`, `QualityEngine`, file-intent/collab tracking, stall watchdog, dead-assignee salvage, and durable snapshots.
- **ALPHA VISION Core + Windows Native Backend (`crates/alpha-vision/`, `crates/alpha-sys/src/windows_desktop.rs`)** — Win32 GDI/DWM capture, ROI & HUD exclusion, `SendInput` control, `SafetyController` state machine, Double-Escape emergency stop, physical approval tokens, local stdio MCP server (`8` `desktop_*` tools), web UI console (`alpha vision ui`), and mock backend tests.
- **Session Harness API & TypeScript SDK (`crates/alpha-harness-api`, `sdk/typescript`)** — versioned bridge (`alpha api-bridge`, Unix) and `@alpha-code/sdk` package.
- **Formal Verification & Safety Budgets (`verification/`, `scripts/`)** — Kani, TLA+, and Lean models plus CI ratchets for file sizes, panics, swallowed errors, dependency boundaries, and `unsafe` outside `alpha-sys`.
- **Open-Source Identity & Governance Ecosystem** — dual-license root files (`LICENSE-MIT`, `LICENSE-APACHE`), `NOTICE`, `THIRD_PARTY_LICENSES.md`, issue forms, PR template, `CODEOWNERS`, brand SVGs, and structured technical documentation.

## Current / In Progress (Partially Implemented or Pending Wiring)

- **9-View TUI Control Center (`crates/alpha-tui-render/src/control_center.rs`, `crates/alpha-tui/src/tui/control_center.rs`)** — renderer and snapshot adapter exist with all 9 tabs (`Overview` through `Vision`), but key mapping currently covers tabs `1`–`8` only and the overlay is not yet wired into the main TUI event/render loop.
- **Non-Windows `alpha-vision` Backends (`crates/alpha-vision/src/platform/`)** — `linux_x11.rs`, `linux_wayland.rs`, and `macos.rs` define capability reporting, but their capture/input/enumeration methods currently return `bail!` errors; only Windows and the deterministic `MockDesktopBackend` execute live operations.
- **Complete License & Provenance Audit** — 297 of 946 external `Cargo.lock` packages were absent from the local offline cache, `vendor/ratatui-alpha/` and `vendor/agentgrep/` need verbatim `LICENSE` files restored, and mixed-provenance first-party `.rs` files require ownership verification before bulk SPDX headers.
- **Repository Consolidation & First Public Launch** — reconcile `github.com/gokulrajmisox/alpha-code` vs `github.com/alpha-code/alpha-code` references, update legacy `jcode` diagrams (`docs/images/high-level.png`, `docs/images/swarm.png`), remove or archive stray root scratch files, and publish the canonical repository.
- **Existing Refactor Plans (`docs/plans/`)** — ongoing work documented in `CLIENT_CORE_PRESENTATION_SPLIT_PLAN.md`, `SERVER_SERVICE_SPLIT_PLAN.md`, `COMPILE_PERFORMANCE_PLAN.md`, and `CODE_QUALITY_10_10_PLAN.md`.

## Future Proposals (Planned / Experimental — Not Guaranteed)

- **Live Linux X11 & macOS Desktop Backends for `alpha-vision`** — native X11/SHM/XTest and macOS CoreGraphics/`CGEvent` implementations wired through `crates/alpha-sys`.
- **Wayland Portal Capture Integration** — `xdg-desktop-portal` ScreenCast support while maintaining transparent reporting of synthetic-input restrictions.
- **Control Center Full Keyboard & Live Telemetry Wiring** — map tab `9:Vision` and wire live lease, dead-letter, recovery, and comm-feed streams into the TUI overlay.
- **Memory Graph & MCP Skills (`docs/plans/MEMORY_GRAPH_PLAN.md`, `docs/plans/MCP_SKILLS_PLAN.md`)** — exploratory design plans not yet committed to a release date.
- **Cross-Device Worktree Sync (`docs/proposals/CROSS_DEVICE_WORKTREE_SYNC.md`)** — design proposal for synchronizing Git worktrees across machines.

## Long-Term Direction

- Preserve a low-memory, local-first native Rust runtime with zero heavyweight external orchestration frameworks.
- Expand verifiable safety invariants (`verification/` + `alpha-sys` boundary) as desktop and multi-agent autonomy grows.
- Keep provider routing strictly vendor-neutral with live catalog discovery and offline fallbacks.
- Strengthen transparent contributor workflows and deterministic cross-platform CI across Linux, macOS, Windows, and FreeBSD.
