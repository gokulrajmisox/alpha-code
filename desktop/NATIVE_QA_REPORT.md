# ALPHA CODE Desktop — Native Windows Integration QA Report

**Date:** 2026-12-19  
**Branch / Commit:** `feat/art-direction-reset` @ `afa1174` (no source modifications, no Git commits/pushes)  
**Environment:** Windows (PowerShell 5.1), `rustc`/`rustup` default toolchain `stable-x86_64-pc-windows-gnullvm`, Node `v24.15.0`, WebView2 Runtime, `15.23 GB` RAM  
**App Binary Tested:** Native Tauri 2 executable (`alpha-code-desktop.exe`) embedding `desktop/dist` at `http://tauri.localhost/` via `--features tauri/custom-protocol` (built from an unmodified-source scratch manifest with `crate-type = ["rlib"]` to bypass the P0 Windows `cdylib` linker failure documented below).

---

## Executive Summary

The native Tauri 2 WebView2 shell renders cleanly with **zero Rust panics, zero console errors, zero uncaught exceptions, zero CSP violations**, and genuine local font bundling (`Geist Sans 400/500`, `Geist Mono 400`). Local workspace CRUD, Git metadata, test/command execution, path-traversal blocking, `.env`/`.key` redaction, `FuseButton` 4-second undo/Escape, system RAM reporting, and restart persistence all work end-to-end.

However, native integration testing against the **real `C:\Users\gokul\.alpha` directory**, a **real BOM-free `mcp.json` / `swarm.json` fixture**, and the **live native Windows `alpha-vision` service** uncovered **multiple P0/P1 release blockers**:

- **P0 — Windows `cdylib` build failure:** Default `cargo build` and `cargo build --bin alpha-code-desktop` fail to link on `x86_64-pc-windows-gnullvm` (`129,720 > 65,535` COFF exports).
- **P0 — `mcp.json` schema mismatch & silent data-loss overwrite:** Real `alpha` uses `"servers"`; Desktop only reads/writes `"mcpServers"`, hides real servers (`node_repl`), and silently wipes any unparseable/BOM `mcp.json`.
- **P0 — `vision_confirm` swallows HTTP `409 Conflict`:** Invalid/expired approval tickets return `Ok(status)` over IPC, causing the UI to display `"Action approved"`.
- **P1 — `desktop-secrets.env` plaintext & disconnected:** Keys are written in plaintext (no Windows ACL restriction, contradicting the onboarding copy `"keys stay encrypted/write-only"`) and are never read by `alpha` CLI/daemon or passed to child processes.
- **P1 — `ALPHA VISION` wire schema mismatches (5 fields):** `audit_tail` vs `audit_log`, `active_lease.owner_agent_id` vs `active_owner`, `last_stop_reason` vs `last_reason`, `pending_confirmation.summary` vs `action_summary`, and `windows[].is_foreground` vs `focused`.
- **P1 — `swarm.json` schema mismatch:** Real `PersistedSwarmState.members` is a JSON array (`Vec`), while `get_agents_snapshot()` calls `.as_object()`, dropping all real agents.
- **P1 — Missing native file/folder dialogs & missing `alpha.exe`:** No `tauri-plugin-dialog`; composer attachments pass filenames only.

---

## Test Results Matrix (Priorities 1–14)

| # | Test Case | Expected Behavior | Actual Behavior | Status | Evidence / Notes |
|---|---|---|---|---|---|
| 1 | **Build & launch native Tauri 2 app** | `cargo build` succeeds and launches native `"ALPHA CODE"` window with embedded frontend. | Default `cargo build` and `cargo build --bin alpha-code-desktop` failed: `ld.lld: error: too many exported symbols (got 129720, max 65535)` due to `crate-type = ["staticlib", "cdylib", "rlib"]` in `desktop/src-tauri/Cargo.toml`. Bare `cargo build` also points to `devUrl: http://localhost:1420/` without `tauri/custom-protocol`. Rebuilt unmodified source from scratch `rlib`-only manifest with `--features tauri/custom-protocol`: built in `35.02s` (`0` warnings), launched natively at `http://tauri.localhost/` (`1280×800`, `window.__TAURI_INTERNALS__ === true`, `Geist Sans 400/500`, `Geist Mono 400`). `tauri.conf.json` also has `bundle.active: false`. | **FAIL** (default build) / **PASS** (scratch `rlib` runtime) | `task-784`, `task-815`, `task-839`, `shot_01_real_home.png` |
| 2 | **Real `~/.alpha/` directory discovery** | Accurately discovers `C:\Users\gokul\.alpha`, live daemons, active agents, MCP config, and binary presence. | Found `alpha_home_exists: true` (`C:\Users\gokul\.alpha`), `servers.json` (`cove`, `pid: 15140`, `alive: false`), `alpha_binary_path: null`, `onboarding_needed: true`. **Defects:** (a) `active_agent_count: 2` counts two **dead** PID files (`15140`, `23740`, both `ALIVE=False`); (b) `mcp_servers: []` misses real `node_repl` under `"servers"`; (c) `connection: "connected"` + sidebar `"local ready"` shown despite no binary, no live daemon, no providers, and Vision offline. | **PARTIAL / FAIL** | `suite_real_readonly.json` |
| 3 | **Workspace selection & project browsing** | Create/import repos, browse files & subdirectories, inspect Git status/commits, block traversal, redact secrets, launch shell. | `create_project`, `import_project`, `list_projects`, `get_workspace_snapshot` (`branch: "main"`, `git_files`), `read_workspace_file` (`README.md`), `.env` & `dummy.key` redaction, `../outside.txt` traversal block (`"Access outside workspace is blocked."`), `run_project_tests` (`exit_code: 0`, `432 ms`), and `run_workspace_command` (`git status --short`, `422 ms`) all passed. **Defects:** (a) Files Explorer disables subdirectories (`disabled={entry.is_dir}` in `WorkspacePage.tsx:308,405`), limiting browsing to root + modified files; (b) `launch_terminal_in_project` passes `-WorkingDirectory` to Windows PowerShell 5.1, which **silently ignores it** (`EXIT=0 PWD=C:\Windows`); (c) `WorkspacePage.tsx:136` `projectAgents` filter is a no-op (shows all agents regardless of project). `open_project_folder` inspected in `lib.rs:1224` (not invoked interactively to avoid popping Explorer). | **PARTIAL** | `suite_b_phase1.json`, PowerShell check |
| 4 | **Native file & folder dialogs** | Native OS file picker (attachments with full path) and folder browser (project create/import). | Not implemented. Zero `tauri-plugin-dialog` dependency in `desktop/src-tauri/Cargo.toml` or `capabilities/default.json`. `PromptComposer.tsx` uses HTML `<input type="file">`, sending only `File.name` strings (no paths or contents). `ProjectsPage.tsx` uses a plain text `<Input>` for `Local folder path`. | **FAIL** | Static audit + `Cargo.toml` / `capabilities/default.json` |
| 5 | **Prompt submission through Rust IPC** | Empty prompt rejected; missing binary honestly reported; real `alpha run` executes with mode, attachments, stdout/stderr streaming, and stop. | Empty prompt returned `Err("Prompt cannot be empty.")`. With `alpha.exe` absent, `submit_prompt` honestly returned `accepted: false`, `start_daemon` returned `ok: false`, and `vision_action("start")` returned `Err`. **Blocked:** Live `alpha run` execution could not be tested because no `alpha.exe` exists on PATH or in `target/` (`D:\alpha-code-main\target\debug` and `D:\projects\alpha-code\target\debug\alpha.exe` both absent). **Code defects:** `submit_prompt` ignores `submission.mode` (`assist`/`review`/`autonomous`), discards `stdout`/`stderr`, has no child-exit watcher or failure toast after spawn, and appends only attachment filenames (`"Attached files: ..."`). | **PARTIAL / BLOCKED** (live `alpha.exe`) | `suite_real_readonly.json`, `lib.rs:889–999` |
| 6 | **Offline & reconnect behavior** | Honest offline states; smooth transition when Vision/daemon comes online; fast local reads. | Tested offline (`vision_reachable: false`) and online (`vision_reachable: true` against live `127.0.0.1:8791`). App stays navigable with zero errors and updates cleanly when Vision is reachable. **Defects:** (a) `get_runtime_overview` hardcodes `connection: "connected"` even with no binary/daemon/providers/Vision; (b) `app-store.tsx:291` blocks **all** initial state in `Promise.all` behind `reqwest`'s 3s TCP timeout to `127.0.0.1:8791`, briefly displaying `offline` / `No projects added yet` after reload (`shot_02_projects.png`). | **PARTIAL** | `suite_real_readonly.json`, `suite_c_vision_live.json`, `shot_02_projects.png` |
| 7 | **Model / provider configuration** | Reject invalid keys, store write-only credentials securely, expose them to `alpha`, keep UI truthful. | Newline key rejected (`"Invalid API key format."`); valid dummy key set `openai.configured = true`, updated header to `1 ready`, and never echoed back. **Defects:** (a) `desktop-secrets.env` stores keys in **plaintext** (`OPENAI_API_KEY=...`) with no Windows ACL restriction (`#[cfg(unix)]` chmod skipped on Windows), contradicting onboarding modal text `"keys stay encrypted/write-only"`; (b) zero references to `desktop-secrets` anywhere in `D:\alpha-code-main\src` or `crates/` — `lib.rs` never loads it into spawned child processes; (c) `config_path` reports `~/.alpha/config.toml`, while Desktop writes `~/.alpha/desktop-settings.json`. | **PARTIAL / FAIL** | `suite_b_phase1.json`, `shot_01_real_home.png`, backend grep |
| 8 | **MCP server operations** | Read/add/remove entries compatible with `alpha`'s `~/.alpha/mcp.json`. | **BOM-free test:** Pre-seeded `{"servers":{"existing_alpha_mcp":...}}` returned `mcp_servers: []`; `add_mcp_server` created a split `"mcpServers"` key alongside `"servers"`; `remove_mcp_server` left `"mcpServers": {}` while `existing_alpha_mcp` stayed invisible. **BOM test (PowerShell 5.1 / Notepad UTF-8 BOM):** `add_mcp_server` silently swallowed the `serde_json` parse error (`.ok().and_then(...).unwrap_or_else(...)`) and **wiped out the entire existing `mcp.json`**! | **FAIL (P0)** | `suite_b_phase1.json`, BOM-free `suite_nobom.mjs` |
| 9 | **ALPHA VISION live integration** | Connect to `127.0.0.1:8791`, capture real frames, show windows, audit log, owner, state transitions, and sync settings. | Tested live against real native Windows `alpha-vision` (`win32-gdi-dwm`, `hud_exclusion_active: true`): `observe` captured a real `1536×864` PNG (`277,010`-char data URL) rendered at `naturalWidth=1536, naturalHeight=864`; `pause`, `resume`, `stop`, `reset` succeeded; `resume` while `STOPPED` properly errored. **Live mismatches:** (a) `audit_tail` (`9` real events) vs `lib.rs` `audit_log` → `ipcAuditLogCount: 0`; (b) `active_lease.owner_agent_id` (`"qa_vision_agent"`) vs `active_owner` → `active_agent: null`; (c) `last_stop_reason` vs `last_reason` → `active_action: null`; (d) `pending_confirmation.summary` vs `action_summary` → `"Sensitive desktop action"`; (e) `windows[].is_foreground` (`1` of `15`) vs `focused` → `windows_focused_count: 0`, `active_window: null`; (f) `AlphaVisionConfig::default()` has `local_only: false`, while Desktop shows `vision_local_only: true` and never syncs `vision_local_only`, `vision_require_approval`, or `vision_mic_allowed`; (g) `vision_set_mic(true)` left `mic_streaming: false` silently because `VoiceMode::TextOnly` forces it off (`voice.rs:27`) while `/api/voice` returns `200 OK`; (h) `vision_action("start")` sleeps `650ms` with `stdout`/`stderr` discarded and logs `"Started ALPHA VISION session"` before verifying startup. | **PARTIAL / FAIL** | `suite_c_vision_live.json` |
| 10 | **Approval workflows** | Render pending ticket accurately, enforce human denial/approval, propagate HTTP errors cleanly. | Real `REVIEWING` ticket `1` rendered `AgentGate` (`"Waiting for approval"`, `"Review in Vision"`); `deny` cleanly transitioned `REVIEWING -> PAUSED` with no desktop input sent. (Physical `allow` was intentionally not invoked on `TypeText` for safety.) **Safety-critical bug:** Raw `POST /api/confirm { "ticket_id": 999999 }` returned `409 Conflict`, yet `vision_confirm` never checks `resp.status().is_success()` and returned **`ok: true`**, so `VisionPage` displays `"Action approved"` on a rejected ticket! Description also lost the real action summary (`"Sensitive desktop action"`). | **FAIL (P0)** | `suite_c_vision_live.json` |
| 11 | **Archive / restore & undo** | Toggle pinned/archived, cancel archive via 4s `FuseButton` or `Escape`, remove without deleting files on disk. | `update_project_flags` transitioned `pinned: true`, `archived: true ("archived") -> false ("idle")`. `remove_project` removed the list entry while preserving `.git` on disk (`createdStillOnDisk: true`). Live WebView2 `FuseButton`: clicking `"Archive"` showed `"4Undo"`, pressing `Escape` cancelled cleanly back to `"Archive"`. | **PASS** | `suite_b_phase1.json` |
| 12 | **Resource monitoring** | Accurate host RAM, reasonable process footprint on 16 GB Windows laptop, clear limits enforcement. | `sysinfo` accurately reported `15.23 GB` total / `3.55–3.67 GB` available RAM. Live native RSS measured: `alpha-code-desktop.exe` `30.3–41.2 MB` + `conhost.exe` `13.7 MB` + `6× msedgewebview2.exe` (`317.0–524.4 MB`) = **`~361–576 MB` total working set**. Swarm/token limits persist in `desktop-settings.json` but are not wired to `alpha`. No per-agent live CPU/RAM metrics. | **PASS** (RAM) / **PARTIAL** (limits) | `task-835`, `task-843`, `suite_real_readonly.json` |
| 13 | **Application restart & persisted preferences** | Persist settings, projects, credentials, and UI prefs across full process kill + relaunch. | Killed and relaunched `alpha-code-desktop.exe` with same isolated `ALPHA_HOME`: `desktop-settings.json` (`theme: "light"`, `default_provider: "openai"`, `default_model: "gpt-5"`, `swarm_max_concurrent_agents: 4`, `vision_local_only: false`, `auto_open_last_project: false`), `desktop-projects.json`, `desktop-secrets.env` (`openai_configured: true`), and `localStorage` (`sidebar collapsed` → `asideWidth: 56`, `inspector open`, `prompt draft`, `onboarding dismissed`) all persisted. **Defect:** `ThemeProvider` (`desktop/src/lib/theme.tsx`) reads only `localStorage["alpha-desktop-theme"]` and ignores `desktop-settings.json` (`theme: "light"` persisted while `data-theme` remained `"dark"`). | **PARTIAL** | `suite_b_phase2_restart.json` |
| 14 | **Logs, panics, IPC errors & exit cleanup** | Zero panics/errors; structured logs; clean child shutdown on exit. | **0** Rust panics, **0** `stderr` output lines, **0** console errors, **0** uncaught exceptions across Suites A, B (launch 1 & 2), BOM-free re-test, and C. **Gaps:** No structured logging/panic hook in `main.rs`/`lib.rs`; no `RunEvent::Exit` or `Drop` cleanup for `AppState.vision_sidecar` or `AppState.running_tasks` (risk of orphaned child processes on exit); `write_json_atomic` shares a single `.tmp` extension per file (potential concurrent write race on `desktop-activity.json`). | **PASS** (runtime stability) / **PARTIAL** (observability) | All `stderr` logs empty, `lib.rs:17–21,87,1511–1546` |

---

## Daemon Protocol & Swarm State Investigation

Inspection of `crates/alpha-protocol`, `crates/alpha-transport`, `crates/alpha-plan`, `crates/alpha-base`, and `crates/alpha-app-core`:

- **Windows Transport (`crates/alpha-transport/src/windows.rs`):** Named Pipes (`\\.\pipe\<stem>-<sha256[..16]>`, derived from lowercase forward-slash socket path — e.g. `C:\Users\gokul\AppData\Local\Temp\alpha-gokul\jcode.sock` in `servers.json`). **Not TCP, not a Unix socket on Windows.**
- **Wire Protocol (`crates/alpha-protocol/src/wire.rs`):** Newline-delimited JSON (`Request` tagged by `"type"`, returning `ServerEvent`).
- **Real Agent / Swarm Control Requests:**
  - Discovery & inspection: `comm_list`, `comm_list_swarms`, `comm_status`, `comm_summary`, `comm_plan_status`, `comm_read_context`, `comm_list_channels`, `comm_channel_members`, `comm_list_models`.
  - Lifecycle & mutation (**coordinator-only**, enforced in `crates/alpha-app-core/src/server/comm_control.rs`): `comm_spawn`, `comm_assign_task`, `comm_assign_next`, `comm_assign_role`, `comm_stop` (optional `force`), `comm_task_control` (`TaskControlAction`: `Start`, `Wake`, `Resume`, `Retry`, `Reassign`, `Replace`, `Salvage` — **no `Pause` or `Cancel` variant**; stopping uses `comm_stop` or session-level `cancel`).
  - Messaging: `comm_message` (`notify` / `interrupt` / `wake`), `soft_interrupt`, `cancel`, `background_tool`.
- **Actual Inter-Agent Traffic Feed:** `~/.alpha/swarm-traffic.json` (`crates/alpha-base/src/swarm_traffic.rs`, storing `id`, `from`, `to`, `report`, `estimated_tokens`; no message payloads). Desktop does not read this yet.
- **Swarm Persistence Schema Mismatch (`crates/alpha-app-core/src/server/swarm_persistence.rs:109–118`):** `PersistedSwarmState.members` is a **`Vec<PersistedSwarmMember>` (JSON array)**, not an object. Confirmed live with BOM-free `swarm-qa.json`: `get_agents_snapshot()` returned `swarms_loaded: 1`, `tasks: [t1]`, **`agents: []`**.
- **Desktop Integration Gap:** `desktop/src-tauri/src/lib.rs` has no named-pipe client; `control_agent` logs a warning event and honestly returns `ok: false` directing users to `alpha` TUI/CLI.

---

## Visual Notes From Native WebView2 Captures

Inspected captures stored in the conversation scratch folder (`native-qa-logs/shot_01_real_home.png` through `shot_07_settings.png`; live Vision desktop capture pixels were deliberately **not** written to PNG):

- `shot_01_real_home.png`: Crisp `Geist Sans`/`Geist Mono`, onboarding dialog correctly shows `Found C:\Users\gokul\.alpha`, misleading copy `"keys stay encrypted/write-only"`.
- `shot_02_projects.png`: Transient `offline` / `No projects added yet` flash while `refreshAll()` awaits the Vision HTTP timeout in `Promise.all`.
- `shot_03_workspace.png`, `shot_04_agents.png`, `shot_06_activity.png`, `shot_07_settings.png`: Label `"Alpha home"` wraps onto two lines inside the `304px` Inspector next to long Windows paths; minor extra horizontal hairline above empty state in `AgentsPage`.

---

## Prioritized Release-Readiness Report

### P0 — Must Fix Before Any Public Windows Release
1. **Fix Windows `gnullvm` `cdylib` build failure** (`desktop/src-tauri/Cargo.toml`): Restrict `cdylib`/`staticlib` to mobile targets (or `rlib` on desktop) so `cargo build`, `npm run tauri:dev`, and `npm run tauri:build` link cleanly without exceeding 65,535 exports. Enable `bundle.active: true` when packaging installers.
2. **Fix `mcp.json` schema mismatch & prevent data-loss overwrites** (`desktop/src-tauri/src/lib.rs`): Read/write/remove the canonical `"servers"` map (also supporting `"mcpServers"` alias), strip UTF-8 BOM if present, and **return an error instead of overwriting** unparseable JSON files.
3. **Check HTTP status in `vision_confirm` & `vision_set_mic`** (`desktop/src-tauri/src/lib.rs`): Return `Err(...)` on non-2xx replies (especially `409 Conflict` for invalid/stale approval tickets) and verify actual returned `mic_streaming` state against `VoiceMode::TextOnly`.

### P1 — High Priority (Core Functional & Security Honesty)
4. **Fix all 5 `ALPHA VISION` JSON field mappings & sync privacy settings**: Map `safety.audit_tail`, `safety.active_lease.owner_agent_id`, `safety.last_stop_reason`, `pending_confirmation.summary`, and `windows[].is_foreground`; sync `vision_local_only` / `vision_require_approval` / `vision_mic_allowed` to the Vision runtime (or clearly surface actual server policy).
5. **Fix `desktop-secrets.env` security & CLI wiring**: Either store keys in OS credential vault (Windows Credential Manager) / `alpha`'s own auth store and pass them into spawned processes, **and** update the onboarding text so it never claims plaintext files are `"encrypted"`.
6. **Fix `get_agents_snapshot()` array parsing & stale PID liveness**: Support `members: Vec` (and keep object fallback if needed); validate PID liveness in `active_pids` / `streaming_pids`; optionally read `swarm-traffic.json` for `AgentRelay`.
7. **Fix Windows `launch_terminal_in_project`**: Pass `.current_dir(&dir)` (or `-Command "Set-Location -LiteralPath ..."`) instead of `-WorkingDirectory`, which PowerShell 5.1 silently ignores.
8. **Decouple `get_runtime_overview` & `refreshAll()` honesty/latency**: Don't hardcode `connection: "connected"` or `"local ready"` when `alpha.exe`/daemon/providers are missing; avoid blocking local IPC reads (`list_projects`, `get_settings`, `list_activity`) on the 3s Vision HTTP probe.
9. **Add `tauri-plugin-dialog` for native file/folder pickers**: Pass real OS paths for attachments and provide a native Browse button for project create/import.

### P2 — Medium Priority (Execution & UX Completeness)
10. **Wire real `submit_prompt` lifecycle**: Pass execution `mode`, capture `stdout`/`stderr` to a bounded buffer/log, watch child exit to notify completion/failure, and implement `RunEvent::Exit` cleanup for `vision_sidecar` and `running_tasks`.
11. **Wire daemon named-pipe client** (`\\.\pipe\<stem>-<sha256[..16]>`) for live `comm_list` / `comm_status` / `comm_stop` / `comm_task_control` (scoped accurately to coordinator permissions; hide unsupported `pause` action unless mapped cleanly).
12. **Unify `theme` persistence & `config_path`**: Reconcile `desktop-settings.json` `theme` with `localStorage["alpha-desktop-theme"]` on boot; show `desktop-settings.json` path accurately instead of `config.toml`.
13. **Workspace Explorer depth & agent scoping**: Allow expanding subdirectories in `WorkspacePage` and scope `projectAgents` to the active workspace.
14. **Atomic temp file uniqueness**: Use unique temp filenames in `write_json_atomic` to prevent concurrent write collisions on `desktop-activity.json`.

### P3 — Low Priority (Polish & Verification)
15. **Add structured logging & panic hook** in `desktop/src-tauri/src/main.rs` / `lib.rs` (redacting secrets) so crashes leave diagnostics in `~/.alpha/logs/`.
16. **Inspector & empty-state layout polish**: Prevent `"Alpha home"` wrapping in the `304px` Inspector; remove duplicate divider above `AgentsPage` empty state.
17. **Verify with compiled `alpha.exe` & physical `allow` approval**: Once P0/P1 fixes land and `alpha.exe` is built, execute live `alpha run`, `alpha serve` named-pipe reconnect, and physical `AgentGate` approval in a safe non-destructive target window (e.g. a dedicated scratch Notepad window).

---

## Remaining Blockers & Scope Limits

- **No compiled `alpha.exe` on this machine:** Live `alpha run` execution, `alpha serve` daemon named-pipe handshake, and `alpha vision ui` sidecar auto-spawn could not be exercised end-to-end (tested missing-binary error paths and live `alpha-vision` crate server directly instead).
- **Physical `allow` confirmation intentionally skipped:** Approving the live `TypeText` ticket would inject keystrokes into the active Windows desktop; invalid-ticket `409` handling and `deny -> PAUSED` were tested safely.
- **No source edits performed:** All findings above are documented only; `D:\alpha-code-main` tracked source remains unmodified.

---

## Addendum — Prompt Composer UX Reconstruction & Phase 0 Architecture Audit

**Date:** 2026-12-19  
**Artifacts Created / Updated:**
- Created [ALPHA_PLATFORM_ARCHITECTURE.md](../docs/ALPHA_PLATFORM_ARCHITECTURE.md) (Phase 0 full 97-crate repository audit, DeskDive/SkyDive audit, security boundaries, Mermaid diagrams, and phased plan).
- Reconstructed [PromptComposer.tsx](./src/components/shell/PromptComposer.tsx), added [PromptComposer.css](./src/components/shell/PromptComposer.css), and updated [HomePage.tsx](./src/pages/HomePage.tsx) (`flex h-full flex-col overflow-hidden` separating scrollable canvas from `shrink-0` bottom composer dock).

### Root Causes Found (BEFORE QA)
- Inline `position: absolute` popovers inside the `sticky bottom-0` composer dock (`HomePage` scroll container) overlapped the `Workspaces` row (`All projects`, `Import`, `+ Create workspace`) when opened at `1280×720`.
- Plain native `<select>` boxes offered no search, no capability/availability metadata, no Agent selector, and had a `+0.8px` vertical offset on `Execution mode` (`Assist`).
- Wrapping the hero headline onto 2 lines (`max-w-[16ch]`) left insufficient vertical breathing room above the composer dock at `1280×720`.

### Reconstruction Verification (AFTER QA)
- **Builds:** `npm run typecheck` (`exit 0`), `npm run build` (`exit 0`, `9.29s`), `cargo check --config "build.rustc-wrapper=''"` in `desktop/src-tauri` (`exit 0`, `1.63s`).
- **4-Resolution Alignment (`1280×720` incl. Inspector OPEN, `1366×768`, `1440×900`, `1920×1080`):** All 7 toolbar controls (`Attach`, `No workspace`, `8x`, `Default model`, `Auto`, `Assist`, `Run`) stayed on 1 row with **`0.00px` Y-diff**, **`0` overlaps**, **`0` clipped controls**, **`0` textarea-toolbar overlap**, and **`0` horizontal overflow**.
- **1280×720 Clearance (after spacing fix, Dark & Light):** Hero headline renders on **1 line** (`47.31px` height); `Workspaces` row clears `.alpha-composer-shell` by **`48.29px`** (`59.09px` to composer card border).
- **Portal Popovers (all 5 PASS):** `Workspace selector`, searchable `Model selector` (honest offline state + `Configure providers`), `Agent selector` (honest `"No active swarm agents detected. No teams or agents are fabricated."` + `Open Agents center`), `Execution mode` (`Assist`, `Plan`, disabled `Autonomous (offline)`), and `Agent & context limits` (`8x`) all render via `createPortal(..., document.body)`, clamp inside the viewport, dismiss on `Escape`, and restore focus to their trigger button.
- **Multiline & Errors:** 3-line `Shift+Enter` grew textarea smoothly (`52px -> 66px`) without toolbar overlap. **`0` console errors / `0` uncaught page errors.**
- **Before / After Screenshots (browser evidence):**
  - Before (`1280×720` Dark): `final_step_227.png`
  - After intermediate (`1280×720` Light, caught Workspaces occlusion): `final_step_250.png`
  - After final (`1280×720` Dark, `48.29px` clearance): `final_step_271.png`
- **Tests not performed in browser preview:** Live provider discovery, real Tauri file-path attachments (`tauri-plugin-dialog` still pending), live `alpha run` submission, and `prefers-reduced-motion` OS media emulation (CSS rules verified present; `page.emulateMedia` unavailable in browser sandbox).
