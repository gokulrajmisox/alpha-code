# ALPHA CODE Phase 2 — Daemon Integration & Multi-Agent Control Report

**Date:** 2026-12-19  
**Branch / Baseline:** `main` @ `d4af3a0` *(note: prompt referenced `feat/art-direction-reset`, which was merged via PR #1 into `main`; per strict working-tree rules, no branch switch, commit, push, merge, or reset was performed)*  
**Toolchain:** Windows (PowerShell 5.1), `stable-x86_64-pc-windows-gnullvm`, Node `v24.15.0`, WebView2 Runtime, Tauri `2.13.1`, `sha2 0.10`, `hex 0.4`, `keyring 3.6.3`  
**Prior Reports:** [NATIVE_QA_REPORT.md](./NATIVE_QA_REPORT.md) · [RELEASE_READINESS_REPORT.md](./RELEASE_READINESS_REPORT.md) · [ALPHA_PLATFORM_ARCHITECTURE.md](../docs/ALPHA_PLATFORM_ARCHITECTURE.md)

---

## Executive Summary

ALPHA CODE Desktop now integrates a real, zero-`unsafe` (`#![forbid(unsafe_code)]`) **Windows Named Pipe NDJSON daemon client** matching `crates/alpha-transport/src/windows.rs` and `crates/alpha-protocol`, real **`swarm-traffic.json`** + **`desktop-comm-log.json`** communication tracking, an expanded **11-provider + custom OpenAI-compatible registry** with honest capability flags and endpoint probing, configurable **agent role profiles**, gated **ALPHA VISION command delegation**, and **debounced event-driven UI updates** (`alpha://daemon-event`).

We also compiled the real **`D:\alpha-code-main\target\debug\alpha.exe`** binary (`357.96 MB`, `exit 0` on `stable-x86_64-pc-windows-gnullvm`) and ran live **Desktop ↔ `alpha.exe serve`** Named Pipe tests including kill + restart automatic reconnection. Live testing caught and fixed a real protocol bug in `client_lightweight_control.rs` (`{"type":"ack","id":N}` preceding actual `Comm*` replies), dropping reconnect churn from `117` to `11` across two full daemon lifecycles with `0` console errors, `0` exceptions, and `0` stderr lines.

**Honesty boundary:** Multi-agent LLM conversations (agents autonomously spawning and messaging each other via live models) were **NOT** demonstrated end-to-end because no cloud API keys or running Ollama model server are configured on this machine. All daemon transport, protocol parsing, error classification, persistence, and restart-recovery layers **WERE** verified directly with real Named Pipes and real `alpha.exe serve` processes.

---

## 1. Architecture & Protocol Discovered

Inspected directly in `crates/alpha-transport`, `crates/alpha-protocol`, `crates/alpha-plan`, `crates/alpha-base`, and `crates/alpha-app-core`:

- **Windows Transport (`crates/alpha-transport/src/windows.rs`):** Named Pipes derived as `\\.\pipe\<sanitized-stem>-<sha256(lowercase forward-slash path)[..16]>`. *(Note: upstream unit test literals in `windows.rs` still hold pre-rename `jcode` hashes; real `C:\Users\gokul\.alpha\servers.json` also uses `jcode.sock`. Formula matches byte-for-byte.)*
- **Two-Frame Lightweight Control Protocol (`client_lifecycle.rs:198–230`, `client_lightweight_control.rs:297`):**
  - `ping` returns `{"type":"pong","id":N}` and keeps the connection open.
  - All other lightweight `Comm*` requests emit **`{"type":"ack","id":N}` first**, then the correlated payload (`comm_swarms`, `comm_members`, `comm_status_response`, `comm_summary_response`, `comm_plan_status_response`, `comm_context`, `comm_list_models_response`, `comm_task_control_response`, `done`, or `error`), and then **close the pipe** (one-shot per request).
- **Verified Coordinator & Ownership Rules:**
  - `comm_list_swarms` accepts an empty `session_id` and discovers live `swarm_id` + `coordinator_session_id`.
  - `comm_stop` enforces spawner/ancestor ownership unless `force=true` is explicitly supplied (`swarm_stop_target.rs`).
  - `comm_task_control` validates `TaskControlAction` (`crates/alpha-plan/src/lib.rs:287`): **`start`, `wake`, `resume`, `retry`, `reassign`, `replace`, `salvage`**. **No `pause` or `cancel` variant exists.**
  - `comm_message` supports `require_target: true` to prevent accidental broadcasts.
- **Traffic Feed (`crates/alpha-base/src/swarm_traffic.rs`):** Daemon-owned `~/.alpha/swarm-traffic.json` (read-only from Desktop, capped at 1 MiB, stores Rust `SystemTime` `{ secs_since_epoch, nanos_since_epoch }` + `flight: { id, from, to, report, estimated_tokens }` — **no message payloads**).

---

## 2. Files Added & Modified

### New Rust Modules (`desktop/src-tauri/src/`, `#![forbid(unsafe_code)]`)
- [daemon_client.rs](./src-tauri/src/daemon_client.rs) — Pure `tokio` Named Pipe / Unix Socket NDJSON client: exact pipe derivation, BOM-safe `servers.json` discovery, `u64` request-ID correlation, **`ack`-frame skipping**, bounded 8 MiB line reader, `ERROR_PIPE_BUSY` retry backoff, connect/request timeouts, graceful shutdown, auto-reconnect on pipe drop/daemon restart, error classification (`daemon_offline`, `pipe_unavailable`, `timeout`, `protocol_error`, `unauthorized`, `unsupported_action`, `daemon_error`), filtered push event callback, plus 4 unit/Named Pipe integration tests.
- [swarm_traffic.rs](./src-tauri/src/swarm_traffic.rs) — Read-only `swarm-traffic.json` parser (`SystemTime` + ISO-8601 fallback) and secret-redacted atomic `desktop-comm-log.json` delivery/failure tracker.
- [provider_registry.rs](./src-tauri/src/provider_registry.rs) — 11 built-in provider descriptors (`openai`, `anthropic`, `gemini`, `deepseek`, `mistral`, `openrouter`, `ollama`, `lm_studio`, `groq`, `together`, `fireworks`) + custom OpenAI-compatible persistence (`desktop-providers.json`, **no API keys on disk**), accurate capability flags (e.g. Ollama does not falsely advertise unconditional `tool_calling` or `vision`), and safe `probe_provider_endpoint` model discovery.
- [agent_profiles.rs](./src-tauri/src/agent_profiles.rs) — Configurable role profiles (`planner`, `architect`, `research`, `developer`, `reviewer`, `vision`) persisted in `desktop-agent-profiles.json`, storing `api_key_ref` env var names only and rejecting secret values (`sk-` or `>64` chars).

### Modified Backend & Config
- [Cargo.toml](./src-tauri/Cargo.toml) — Added `tokio` `"net"`, `"io-util"`, `"macros"`, `sha2 = "0.10"`, `hex = "0.4"`.
- [secret_store.rs](./src-tauri/src/secret_store.rs) — Expanded `SUPPORTED_PROVIDER_ENVS` to 9 API-key providers (`anthropic`, `openai`, `gemini`, `openrouter`, `deepseek`, `mistral`, `groq`, `together`, `fireworks`) + `is_safe_env_var_name` for custom providers.
- [models.rs](./src-tauri/src/models.rs) — Extended `AgentsSnapshot` (`live_daemon`, `coordinator_session_id`, `daemon_error`, `traffic`, `shared_context`, `plan_status`); added `SharedContextEntry`, `DaemonPlanStatus`, `AgentToolCallSummary`, `AgentDetailSnapshot`.
- [lib.rs](./src-tauri/src/lib.rs) — Wired `DaemonClientManager` into `AppState` (disconnects cleanly in `RunEvent::Exit`), emitted `"alpha://daemon-event"`, upgraded `get_agents_snapshot` & `control_agent` to async Named Pipe IPC with honest persisted fallback, and added 14 new IPC commands (`daemon_status`, `daemon_reconnect`, `get_agent_detail`, `send_agent_message`, `get_swarm_traffic`, `list_daemon_models`, `list_providers_registry`, `save_custom_provider`, `remove_custom_provider`, `probe_provider_endpoint`, `list_agent_profiles`, `save_agent_profile`, `remove_agent_profile`, `vision_delegate_command`).

### Modified Frontend
- [types.ts](./src/lib/types.ts), [ipc.ts](./src/lib/ipc.ts) — Typed all new daemon, traffic, provider registry, role profile, and Vision delegation IPC commands.
- [app-store.tsx](./src/lib/app-store.tsx) — Subscribed to `"alpha://daemon-event"` with `600ms` debounce and unmount cleanup.
- [AgentsPage.tsx](./src/pages/AgentsPage.tsx) — Live daemon status badge, `Reconnect` button, supported actions (`Wake`, `Resume`, `Retry`, `Reassign`, `Stop`), honest protocol note about unsupported `pause`, live `getAgentDetail` tool call history, `comm_message` sender, real `swarm-traffic.json` / `desktop-comm-log.json` feed beneath `AgentRelay`, `PlanGraphStatus`, `SharedContextEntry` list, and role profiles summary.
- [SettingsPage.tsx](./src/pages/SettingsPage.tsx) — All 11 built-in providers + capability metadata badges, live `Test` endpoint probe button, extended API key provider dropdown, and custom OpenAI-compatible provider registration form.
- [VisionPage.tsx](./src/pages/VisionPage.tsx) — Gated `Delegate command` form routing through `vision_delegate_command` / `SafetyController` (surfaces `409 Conflict` rejections and `REVIEWING` approval tickets truthfully).

---

## 3. Supported vs. Unsupported Actions

| Operation | Transport / Protocol | Status | Notes |
|---|---|---|---|
| Daemon discovery & health | `servers.json` + Named Pipe `ping`/`pong` | **Supported & Verified** | Checks OS PID liveness via `sysinfo`. |
| Swarm & member listing | `comm_list_swarms` + `comm_list` | **Supported & Verified** | Skips intermediate `ack` frame; falls back honestly to `state/swarm/*.json` when offline. |
| Agent status & tool summary | `comm_status` + `comm_summary` | **Supported** | Verified via protocol parsing; requires live swarm session. |
| Plan graph & shared context | `comm_plan_status` + `comm_read` | **Supported** | Displays ready/active/blocked/completed/failed/cycle counts & shared keys. |
| Stop / cancel agent | `comm_stop` (`force` explicit) | **Supported & Verified** | Rejects non-owned targets as `unauthorized` unless `force=true`. |
| Task control (`start`, `wake`, `resume`, `retry`, `reassign`, `replace`, `salvage`) | `comm_task_control` | **Supported & Verified** | Rejects unknown/unsupported actions before sending. |
| **`pause` agent** | *(not in `TaskControlAction`)* | **Explicitly Unsupported** | Honestly returns `ok: false` (`unsupported_action`) directing users to `comm_stop` or `TaskControlAction` variants. |
| Direct agent message | `comm_message` (`require_target: true`) | **Supported & Verified** | Records delivery/failure metadata in `desktop-comm-log.json` (secrets redacted). |
| Daemon model catalog | `comm_list_models` | **Supported** | Requires live coordinator session; reports `no_swarm` honestly when idle. |
| Vision command delegation | `POST /api/command` | **Supported & Verified (HTTP)** | Never bypasses `SafetyController`; propagates `409 Conflict`. |

---

## 4. Verification Evidence & Exact Results

| Check | Result | Evidence |
|---|---|---|
| `npm run typecheck && npm run build` (`desktop/`) | **PASS** (`exit 0`, `10.81s`) | Local Geist Sans/Mono bundled; zero TS errors. |
| `cargo test --offline --config "build.rustc-wrapper=''" --lib` (`desktop/src-tauri/`) | **PASS** (`23 passed; 0 failed; 0 ignored`, `0.25s`) | Covers `path_to_pipe_name` vectors, `ack` + unsolicited `swarm_status` + `comm_swarms`, `comm_list`, `comm_stop` auth error & `force=true`, `pause` rejection, `retry` acceptance, `comm_message` target guard, socket-change reconnect, `swarm-traffic.json` `SystemTime` parsing, provider registry (12 incl. custom), profile secret-ref rejection, plus all 16 prior P0/P1/P2 tests. |
| `cargo build --offline --config "build.rustc-wrapper=''" --features tauri/custom-protocol` | **PASS** (`exit 0`, `19.38s`, `0` warnings) | Produced `desktop/src-tauri/target/debug/alpha-code-desktop.exe`. |
| `cargo check --config "build.rustc-wrapper=''" --bin alpha` (root 97 crates) | **PASS** (`exit 0`, `9m 27s`) | All 97 crates compile cleanly on `stable-x86_64-pc-windows-gnullvm`. |
| `cargo build --offline --config "build.rustc-wrapper=''" --bin alpha` | **PASS** (`exit 0`, `9m 35s`) | Produced `D:\alpha-code-main\target\debug\alpha.exe` (`357,962,752` bytes). |
| **Live `alpha.exe serve` Named Pipe e2e + Restart (`task-1243`)** | **PASS** (`NODE1_RC=0`, `NODE2_RC=0`, `DESKTOP_STDERR_LEN=0`) | Connected to `alpha.exe serve` (`pid 18324`, `qa-phase2`) over `\\.\pipe\qa-daemon-be3d3954a11635f2` (`reconnect_attempts: 2 -> 6`, `live_daemon: true`, `connection: "connected"`). Killed `pid 18324`, launched `pid 12688` (`qa-phase2-restarted`), auto-reconnected cleanly (`reconnect_attempts: 7 -> 11`). `pause` rejected honestly; `stop`/`list_daemon_models` honestly reported no active swarm coordinator; failed stop persisted to `desktop-comm-log.json` (`traffic_count: 0 -> 1`). `0` console errors, `0` exceptions. |
| **Isolated Native WebView2 Phase 2 Suite (`suite_phase2_qa.mjs phase2`)** | **PASS** (`NODE_RC=0`, `STDERR_LEN=0`) | `swarm-traffic.json` (`SystemTime`): `2` entries parsed (`qa-f2` newest). Provider registry: `11` built-ins → custom `qa-vllm` (`12`) → local HTTP `/v1/models` probe (`HTTP 200`, `["qa-local-7b","qa-coder-14b"]`) → removed (`11`). Role profiles: `6` defaults → `sk-` rejected in `api_key_ref` → saved (`7`) → removed (`6`). `vision_delegate_command`: destructive rejected (`HTTP 409 Conflict`), non-destructive transitioned to `REVIEWING` ticket `42`. `0` console errors, `0` exceptions. |
| **Read-Only Launch vs. Real `C:\Users\gokul\.alpha`** | **PASS** (`NODE_RC=0`, `STDERR_LEN=0`) | Reported `connection: "offline"`, `daemon_alive: false`, `live_daemon: false`, `active_agent_count: 0`, `providerCount: 11`, `unsupported_actions: ["pause"]`. Zero mutation of real `~/.alpha` config/secret files. |

### Live Bug Found & Fixed During Phase 2 QA
- **Symptom:** Initial live `alpha.exe serve` run (`task-1225`) reported `reconnect_attempts: 83 -> 117` in ~3 seconds.
- **Root cause:** `client_lightweight_control.rs:297` emits `{"type":"ack","id":N}` before every `Comm*` reply frame. `daemon_client.rs` resolved early on `ack`, leaking the real `comm_swarms` reply into `"alpha://daemon-event"`, which triggered `app-store.tsx` → `refreshAgents()` in a tight loop.
- **Fix:** Skip `event_type == "ack"` frames in `daemon_client.rs`, restrict unsolicited forwarding to `swarm_status` / `swarm_plan` / `swarm_plan_proposal` / `notification` / `swarm_event`, and debounce `"alpha://daemon-event"` by `600ms` in `app-store.tsx`. Re-verified in `task-1243`: `reconnect_attempts` dropped from `117` → **`11`**.

---

## 5. Security & Authorization Summary

- **No `unsafe` added:** `daemon_client.rs`, `swarm_traffic.rs`, `provider_registry.rs`, and `agent_profiles.rs` all compile under `#![forbid(unsafe_code)]`.
- **Coordinator ownership preserved:** `comm_stop` defaults to `force=false`; unauthorized stops return `DaemonError { kind: "unauthorized" }` without auto-escalating.
- **Secrets isolated:** `desktop-providers.json` and `desktop-agent-profiles.json` never store API keys (`api_key_ref` rejects `sk-` values and strings >64 chars); keys stay in OS Credential Manager via `secret_store.rs` and are redacted in `desktop-comm-log.json`, `desktop.log`, and Activity.
- **Vision safety intact:** `vision_delegate_command` routes strictly through `POST /api/command` → `SafetyController`; HTTP `409 Conflict` is never swallowed.
- **No fabricated state:** Offline, no-swarm, and unsupported `pause` states are surfaced honestly everywhere.

---

## 6. Remaining Limitations & Next Steps

1. **Live multi-agent LLM swarm orchestration:** Requires configured provider credentials (or a running local Ollama model) plus an active swarm coordinator session created via `alpha run` / TUI to verify live `comm_list` / `comm_message` / `comm_task_control` / `swarm-traffic.json` generation end-to-end with real model turns.
2. **One-shot lightweight control connections:** `alpha.exe serve` intentionally closes non-`Ping` lightweight control connections after one reply (`client_lifecycle.rs:198–230`), so each `Comm*` call opens a fresh Named Pipe handle. A persistent subscribed read-only monitor stream in `alpha-app-core` would reduce reconnect count to 1 and deliver real-time `SwarmStatus`/`SwarmPlan` push updates without 10s polling.
3. **Standalone `alpha` CLI keyring integration:** Desktop injects OS Credential Manager keys into Desktop-spawned children, but externally launched `alpha` CLI invocations still do not read Windows Credential Manager directly.
4. **Full Workflow Studio UI & NSIS Installer:** Visual DAG builder nodes (`Condition`, `Merge`, `Approval`, etc.) and local NSIS `.exe` installer packaging (previous GitHub download timed out) remain pending for later phases.
5. **Release `alpha.exe` & root `.cargo/config.toml`:** Only debug `target/debug/alpha.exe` was compiled here (release build recommended before shipping). Root `.cargo/config.toml` still applies POSIX `scripts/rustc-parallel-frontend` unless `--config "build.rustc-wrapper=''"` is passed on Windows.
