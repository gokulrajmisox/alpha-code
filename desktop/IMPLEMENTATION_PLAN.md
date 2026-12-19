# ALPHA CODE Desktop — Audit & Frontend Implementation Plan

## 1. Existing Repository Audit

- **Rust backend & runtime:** Root workspace (`Cargo.toml`, `alpha-code` v`1.10.0`, 99 members). Provides `alpha` CLI, shared daemon (`alpha serve` over Unix sockets / Windows named pipes via `crates/alpha-transport`), swarm/DAG orchestration (`alpha-swarm-core`, `alpha-plan`, `server/{orchestrator,comm_engine,collab_engine,quality_engine,resilience}.rs`), MCP client (`alpha-base/src/mcp/`), provider runtimes (`alpha-provider-*`), and `alpha-sys` OS FFI isolation.
- **Existing desktop shell:** None in this repository (`AGENTS.md` notes a prior GPUI app lived in a separate repo; `crates/alpha-gpui-components` is standalone and excluded from the root workspace).
- **Existing HTTP / API surfaces:**
  - `crates/alpha-vision/src/ui_server.rs` — real local HTTP API on `127.0.0.1:8791` (`/api/status`, `/api/windows`, `/api/observe`, `/api/pause`, `/api/resume`, `/api/stop`, `/api/reset`, `/api/provider`, `/api/confirm`, `/api/deny`, `/api/command`, `/api/annotate`, `/api/voice`).
  - `crates/alpha-harness-api` / `crates/alpha-harness-api-server` — versioned socket/stdio bridge (`alpha api-bridge`, Unix-only).
  - Local persistence under `~/.alpha/` (`servers.json`, `sessions/`, `session-metadata-v1.sqlite3`, `state/swarm/`, `config.toml`, `mcp.json`, `active_pids/`, `streaming_pids/`).
- **Host platform verified:** Node `v24.15.0`, npm `11.12.1`, `rustc 1.100.1`, Windows WebView2 Runtime `159.0.4402.55`.
- **Selected desktop shell:** **Tauri 2** (`desktop/src-tauri/`) as a standalone Cargo package so the 99-member root workspace, CLI, and TUI remain completely untouched and lightweight.

## 2. Architecture

```
desktop/
  src/
    components/
      alpha-motion/   # Selective React Bits-inspired motion primitives (no WebGL)
      brand/          # Split-apex monolith mark & ALPHA CODE wordmark
      shell/          # Collapsible sidebar, top bar, command palette, toasts, dialogs
      ui/             # Tokens, buttons, inputs, cards, badges, skeletons, empty states
    pages/            # Lazy-loaded routes: Home, Projects, Workspace, Agents, Vision, Activity, Settings
    onboarding/       # Guided first-run setup using real local environment checks
    lib/
      types.ts        # Strict TS types matching Rust backend IPC DTOs
      ipc.ts          # Typed Tauri invoke() wrapper + honest offline fallback (no fake data!)
      theme.tsx       # Full Light / Dark / System theme engine (CSS custom properties)
      app-store.tsx   # Scoped React state & event subscriptions with clean teardown
      utils.ts        # cn(), friendly status copy translator, formatters
  src-tauri/
    Cargo.toml        # Standalone Tauri 2 Rust host (serde, toml, reqwest, tokio, chrono, uuid)
    src/
      main.rs
      lib.rs          # Tauri commands: projects, workspace git/files/tests, daemon/agents,
                      # config/providers/MCP (secrets write-only), alpha-vision proxy, activity
```

## 3. Selective React Bits Evaluation

- **Adopted (high UX value, zero WebGL, `prefers-reduced-motion` aware):** `BlurText`, `SplitText`, `SpotlightCard` (CSS custom properties on ref — zero React re-renders), `MagnetButton`, `AnimatedContent`, `AnimatedList`, `ShinyText`, `CountUp`, `ClickSpark`.
- **Deferred / Rejected for v1:** WebGL `Particles` (GPU/battery cost on 16 GB laptops), `TextPressure` (distracting in a focused engineering tool), `GlareHover` overload, and heavy `VariableBlur` overlays.

## 4. Truthful Backend State Guarantee

- Every page implements **loading, empty, success, failure, and offline** states.
- No fake agents, mock desktop frames, simulated git diffs, or fabricated metrics are shown in production.
- Secrets and API keys are never returned to the frontend in plaintext; provider/account checks return boolean presence indicators only.
- Existing CLI and TUI remain completely intact and accessible from **Settings -> Advanced Developer Settings** and the project workspace terminal drawer.

## 5. Incremental Delivery Order

1. Design system & dual themes (`#090A0C` dark / `#F3F3EF` light, offline bundled Space Grotesk / Inter / JetBrains Mono).
2. Application shell (collapsible sidebar, top bar, `Ctrl+K` command palette, shortcuts, toasts, confirmation dialogs, onboarding).
3. Home (natural-language composer, 6 quick actions, calm recent overview).
4. Projects gallery (create, import, open, search/filter, pin, archive).
5. Project Workspace (overview, task progress, agent activity, changed files, Git status, test runner, preview, collapsible terminal drawer).
6. Agent Center (beginner-friendly default view + Advanced DAG/events toggle).
7. ALPHA VISION (real preview frames, safety controls, E-stop, approval prompts, mic/capture indicators).
8. Activity feed (virtualized with `@tanstack/react-virtual`, project/agent/event filters).
9. Settings (all 10 sections, write-only API key entry, guided provider setup).
10. Tauri 2 Rust IPC backend + full build/typecheck/lint/runtime verification.
