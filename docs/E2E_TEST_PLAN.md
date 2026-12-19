# ALPHA CODE Desktop — End-to-End Test Plan

## 1. Objective & Scope

Validate the complete **ALPHA CODE** and **ALPHA VISION** desktop application (`D:\alpha-code-main\desktop`) across frontend UX, creative studio interactions, Tauri 2 Rust IPC, AI provider adapters, deterministic agent execution harness, multi-agent profiles & daemon coordination, ALPHA VISION desktop safety, local-first voice engine, project/workspace file isolation, SQLite persistence, security boundaries, and Windows 11 resource behavior.

**Environment Target:** Windows 11 Home (10.0.26300), 16 GB RAM, RTX 2050 (4 GB VRAM class), Rust `1.100.1` (`stable-x86_64-pc-windows-gnullvm`), Node `v24.15.0`, npm `11.12.1`, WebView2 native runtime.

**Data Isolation Rules:**
- Every mutating test runs against an isolated temporary `ALPHA_HOME` and `WEBVIEW2_USER_DATA_FOLDER`.
- Never read/modify `~/.alpha` or `C:\Users\gokul\AppData\Local\ALPHA CODE`.
- API keys (when supplied for live provider tests) are read strictly in memory into isolated child-process env vars and scrubbed before logging. Zero raw or partial secret values are ever written to logs, docs, or Git.

---

## 2. Test Layers & Suites

| Layer | Suite / Command | What It Verifies |
| --- | --- | --- |
| Static / Format | `cargo fmt --check`, `cargo clippy --offline --lib`, `npm run typecheck` | Formatting, Rust correctness lints, TypeScript strict checking |
| Frontend Build | `npm run build` (`tsc -b && vite build`) | Production bundle integrity, asset resolution (local Geist fonts) |
| Rust Unit & Integration | `cargo test --offline --config "build.rustc-wrapper=''" --manifest-path desktop/src-tauri/Cargo.toml --lib` | Execution state machine (20 deterministic lifecycle tests), Named Pipe daemon client, MCP config BOM/atomicity, secret store, logger redaction, provider discovery parsers, vision schema/gate/confirm, voice VAD/WAV/intent/local-only guard, path traversal & shell safety guards |
| Crate Regression | `cargo test --offline` on `alpha-memory` & `alpha-vision` | SQLite persistence/migrations/backup, perception/OCR/safety controller |
| Native WebView2 E2E (Offline / Loopback) | `suite_studio_e2e.mjs` (CDP against real `alpha-code-desktop.exe`) | Launch, dual-brand header, monochrome check (zero blue), `ModelSelector` spatial expansion + search + provider switching + live loopback discovery + keyboard nav, `ProviderSelector`, `AgentComposer` CRUD persistence, `VisionModeSelector` (4 modes + honest Background), `PromptComposer` focus/attachments/drag-drop/Enter/Shift+Enter/Stop, `CommandPalette`, resize (`1024×680`, `1280×720`, `1440×900`), dark & light themes, reduced motion, console/exception cleanliness |
| Native WebView2 E2E (Live Providers) | `suite_live_providers_e2e.mjs` (real API keys in memory) | Live registry flags, `/models` discovery, `start_execution` lifecycle, terminal immutability on 401/402/429, live streaming/completion + UI composer E2E on working provider |
| Native Project & Security E2E | `suite_security_workspace_e2e.mjs` | Create/open/archive/restore/delete project in temp dir, Unicode filenames, path traversal & `.env`/`.aws`/`.git`/`protected-canary.txt` blocking, symlink escape protection, shell timeout & destructive-command refusal, attachment limits |
| Performance & Memory Sampling | `suite_perf_e2e.mjs` | Cold startup time, idle RSS/working set, CPU at rest, rapid navigation + selector churn memory delta, screenshot capture latency, zero orphan subprocesses |

---

## 3. Feature Verification Scenarios

1. **Home & Header:** Dual brand wordmarks (`ALPHA CODE` / `ALPHA VISION`), active switcher transition, model indicator, offline diagnostics popover, theme toggle (dark/light/system), notifications, workspace rail, inspector, keyboard shortcuts (`Ctrl+K`, `Ctrl+B`, `Ctrl+I`, `G H/P/A/D/S`).
2. **Signature Model Selector:** Anchor-origin expansion, instant search filtering, provider rail navigation, real `/models` discovery with caching, capability display without fabricated metadata, recently used list persisted locally, keyboard arrows/Enter/Escape, error/empty/loading states.
3. **Chat & Prompt Composer:** Multiline growth, Enter submit, Shift+Enter newline, paste, image/file attachments, drag-drop, removal, blocked binary types, 25 MB cap, Send → Stop transition, retry/continue, streaming deltas, markdown code cards with copy, TTS speak/stop, conversation persistence across reload.
4. **Agent Harness Lifecycle:** All states (`CREATED` → `QUEUED` → `INITIALIZING` → `RUNNING` → `THINKING` → `TOOL_CALLING` → `WAITING_FOR_TOOL` → `FINALIZING` → `COMPLETED` and terminal `FAILED` / `CANCELLED` / `TIMED_OUT` / `BUDGET_EXCEEDED`), dedupe suppression, immutable terminals, identical tool loop break, max iterations, startup reconciliation.
5. **Multi-Agent Composition & Coordination:** Blueprint team creation (`AgentComposer`), role/model/provider/tool permissions persistence, separation from live daemon swarm agents, DAG dependencies/parallelism/child-failure propagation (unit-verified in `execution_tests`).
6. **ALPHA VISION Desktop:** Monitor enumeration + DPI, change-gated capture, 4-mode horizontal selector (`Guide`, `Dry Run`, `Act`, `Background`), honest `background_unavailable`, SafetyController pause/resume/take-control/stop/reset, `AgentGate` confirmation rejecting HTTP 409, expanded preview Escape close.
7. **Voice System:** Mic device listing, SAPI voices, VAD click rejection, WAV resampling, local-only cloud STT blocking, Push-to-Talk listener stability (no re-subscribe churn), clean shutdown/interruption.
8. **Projects & Persistence:** Temp repo create/import/filter/pin/archive/restore/remove, Unicode paths, `git status`, file reading with secret redaction, SQLite migrations & restart reconciliation.
9. **Security & Privacy:** Secret redaction (`sk-`, `hf_`, `gsk_`, `xai-`, `nvapi-`, `glpat-`, `Bearer`, JSON secret keys), OS keyring storage, write-only drafts, CSP check, Tauri capability check, `#![forbid(unsafe_code)]`, workspace boundary checks, shell timeout & wipe blocking.
10. **Performance:** Startup timing, RSS memory at idle and after churn, zero console errors/exceptions/panics, zero infinite listener churn.

---

## 4. Acceptance & Honesty Criteria

- Every test result is labeled strictly `PASS`, `FAIL`, `BLOCKED`, `NOT IMPLEMENTED`, or `NOT TESTED`.
- External credit/key failures (e.g., HTTP 402/429/401) and hardware/CLI absences (e.g., missing `whisper-cli`, single-monitor setups) are reported honestly as `BLOCKED` or `NOT TESTED`, never coerced to `PASS`.
- No feature is marked `PASS` without direct runtime or unit/integration execution evidence.
