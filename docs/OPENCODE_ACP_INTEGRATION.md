# OpenCode ACP Integration (Official Protocol Adapter)

## Overview

ALPHA CODE integrates **OpenCode** as an **optional external coding agent** exclusively through OpenCode's officially supported **Agent Client Protocol (`opencode acp`, JSON-RPC 2.0 over stdio)**.

### Compliance & Boundaries

- Does **not** reverse-engineer OpenCode authentication.
- Does **not** extract, read, copy, or reuse private OpenCode credentials or tokens.
- Does **not** bypass free-tier or usage limits.
- Does **not** impersonate the OpenCode client (`clientInfo.name = "alpha-code-desktop"`).
- **Free-tier OpenCode models are NOT claimed to work via direct ALPHA HTTP API requests.** They run strictly inside the official `opencode acp` subprocess managed by OpenCode itself.
- Native ALPHA direct API providers (`provider_registry.rs`) remain completely independent and untouched.

## Architecture

- **Rust adapter:** `desktop/src-tauri/src/opencode_acp.rs` (`#![forbid(unsafe_code)]`, zero extra crate dependencies).
- **Execution integration:** `ExecutionManager::start_opencode_acp` in `desktop/src-tauri/src/execution_harness.rs`, routed strictly when `provider_id == "opencode-acp"` (never silently falling back to another provider).
- **UI:** `Settings → Agents → External Agents` (`desktop/src/components/settings/ExternalAgentsSection.tsx`). No separate chatbot UI is added.
- **Persistence:** `~/.alpha/desktop-opencode.json` stores only `enabled`, `selected_model`, and `session_map` (`alpha_conversation_id -> opencode_session_id`). **No tokens or secrets are stored.**

## Supported Official ACP Lifecycle

1. **Detection:** probes `PATH` and standard Windows locations (`%APPDATA%\npm\opencode.cmd`, `%USERPROFILE%\.opencode\bin\opencode.exe`) and runs `opencode --version`.
2. **Initialize:** sends `initialize` (`protocolVersion: 1`, `fs` and `terminal` client capabilities disabled so OpenCode operates within its own sandbox).
3. **Authentication:** exposes ACP-advertised `authMethods` via `authenticate` and provides an **Official auth login** button that opens the user's own interactive terminal running `opencode auth login`.
4. **Sessions & Context:** invokes `session/load` when `agentCapabilities.loadSession == true` and a prior mapping exists; otherwise creates a fresh thread via `session/new` bound to the validated workspace directory.
5. **Model Discovery & Selection:** reads both modern ACP `configOptions` (`category: "model"` / `id: "model"`) and legacy `models.availableModels` / `models.currentModelId`, and updates models using `session/set_config_option` (falling back to `session/set_model` only on JSON-RPC `-32601`).
6. **Streaming & Tool Activity:** handles `session/update` notifications (`agent_message_chunk`, `agent_thought_chunk`, `tool_call`, `tool_call_update`, `config_option_update`, `plan`, `usage_update`) and emits redacted `alpha://opencode-event` events.
7. **Permission Gate:** reverse RPC `session/request_permission` **never auto-approves**. Requests park behind an explicit user decision (`Allow once` / `Deny` / `Cancel`) with a 120-second fail-safe cancellation timeout.
8. **Cancellation & Crash Recovery:** sends `session/cancel` and `$/cancel_request`, kills the subprocess tree on disconnect or app exit (`RunEvent::Exit`), and detects EOF/crash cleanly to fail all pending waiters.

## Security Measures

- **Scoped subprocess env:** clears inherited environment (`env_clear()`) and passes only standard OS/XDG path variables needed for OpenCode to reach its own official config/auth store. ALPHA keyring secrets and `DATABASE_URL` are never passed into `opencode`.
- **Credential redaction:** stderr tail, tool activity, error strings, and streaming chunks pass through `redact_secrets`.
- **Working directory restriction:** `connect` and `ensure_session` reject missing or non-directory paths.
- **Concurrency protection:** a per-session `turn_busy` guard rejects overlapping prompt turns so concurrent calls cannot corrupt the session stream.

## Official Installation Guidance (When Unavailable)

- `npm install -g opencode-ai`
- `winget install SST.opencode`
- `choco install opencode`
- Authenticate officially: `opencode auth login`
- Docs: https://opencode.ai/docs/acp/

## Attribution & Licensing

- **OpenCode** is developed by Anomaly / SST and distributed under the **MIT License** (see https://github.com/anomalyco/opencode). ALPHA CODE does not bundle or redistribute OpenCode source or binaries; users install the official CLI independently.
- **Agent Client Protocol (ACP)** specification is published under the **Apache License 2.0** (see https://agentclientprotocol.com/). ALPHA CODE implements an independent clean-room Rust JSON-RPC 2.0 client against the published specification.

## Verification Notes

- **Protocol-accurate stdio mock test (`opencode_acp::tests::full_acp_stdio_lifecycle_streaming_permission_cancel_and_crash`):** PASS — verifies `initialize`, `authenticate`, `session/new`, `configOptions` model discovery, `session/set_config_option`, streaming chunks + tool activity, `session/request_permission` explicit approval, mid-turn `session/cancel`, unexpected subprocess exit recovery, and persistence across manager restart.
- **Live OpenCode `1.19.6` production binary round-trip (`opencode_acp::tests::live_opencode_acp_binary_round_trip_isolated_xdg`):** PASS (`8.86s`, isolated `XDG_*` directories) — verified ALPHA's actual `OpenCodeAcpManager` spawns `opencode.cmd acp --cwd <dir>`, negotiates `protocolVersion: 1` (`agentInfo: { name: "OpenCode", version: "1.19.6" }`, `loadSession: true`, `authMethods: [{ id: "opencode-login", name: "Login with opencode" }]`), creates a real session via `session/new` (10 models reported via `configOptions`, including `opencode/big-pickle`, `opencode/deepseek-v4.1-flash-free`, `opencode/flint-v1.1-free`, `opencode/hy4-flash-free`, `opencode/iceman-free`, `opencode/mimo-v2.6-flash-free`), and streams a real `session/prompt` response (`"PONG"`, `stopReason: "end_turn"`, `stderr` length `0`).
- **Host database finding (unmodified):** the development host had a pre-existing `C:\Users\gokul\.local\share\opencode\opencode.db` (`22 MB`, Oct 2026) whose legacy schema fails on `opencode 1.19.6` with `"Database is not empty and has no session table"`. `opencode_acp.rs` detects this exact stderr error and surfaces actionable recovery guidance without ever deleting or modifying user data.
- **Interactive account login:** `opencode auth login` requires interactive user sign-in inside the user's own terminal after resolving the legacy `opencode.db`; ALPHA never reads, intercepts, or stores OpenCode credentials.
- **Full Rust suite:** `71/71` existing + mock ACP tests PASS (`0.74s`); `3/3` `opencode_acp` tests (including live `1.19.6` binary test) PASS (`8.86s`).
- **Live WebView2 E2E (`suite_opencode_e2e.mjs`):** `ok: true`, `consoleErrors: []`, `exceptions: []`.
