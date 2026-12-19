# Project ALPHA — Platform Architecture & Phased Expansion Plan

**Status:** Phase 0 Audit Complete (Baseline commit `afa1174` on `feat/art-direction-reset`)  
**Scope:** Architecture audit and dependency-aware implementation plan covering **ALPHA MODELS**, **ALPHA CORE**, **ALPHA VISION**, and the **React 19 + Tauri 2 Desktop** product shell.  
**Core Rule:** Extend the existing 97-crate Rust workspace incrementally. Never replace working Rust subsystems with a separate Python backend, never weaken existing safety gates, and preserve CLI/TUI workflows.

---

## 1. Repository Audit Summary

### 1.1 Existing Rust Workspace Inventory (97 Crates)

| Domain | Existing Reusable Crates & Modules | Current Maturity | Gaps vs. Target Platform |
|---|---|---|---|
| **Orchestration & Scheduling** | `alpha-agent-runtime` (`InterruptSignal` epoch-safe cancel, `SoftInterruptQueue`, `BackgroundToolSignal`, `GracefulShutdownSignal`), `alpha-swarm-core` (`collab`, `comms`, `quality`, `resilience`, `runtime`), `alpha-plan` (`VersionedPlan`, `PlanItem`, `PlanItemMeta`, `TaskCheckpoint`, `AdaptiveScheduler`, `WorktreePolicy`, cycle detection), `alpha-todo-policy` (`await_dependency`, `lane_dependency`, `store`) | **Implemented** (CLI/daemon) | No persisted custom Agent Studio profiles; no general Workflow DAG node types (`Condition`, `Merge`, `MCP Tool`, `Vision`, `Approval`, `Retry`, sub-workflows); no visual builder IPC. |
| **Transport & Protocol** | `alpha-protocol` (NDJSON `Request`/`ServerEvent`, `comm_*` swarm controls, `TaskControlAction`), `alpha-transport` (Unix sockets + Windows Named Pipes `\\.\pipe\<stem>-<sha256[..16]>`), `alpha-harness-api` / `alpha-harness-api-server` (Unix-only API bridge) | **Implemented** (CLI/daemon; bridge Unix-only) | `desktop/src-tauri` lacks a Named Pipe client; `control_agent` currently returns `ok: false`. No `Pause`/`Cancel` variant inside `TaskControlAction` (stopping uses `comm_stop` / `cancel`). |
| **Providers & Routing** | `alpha-provider-core` (`Provider` trait, `ModelCapabilities`, `pricing`, `reasoning`, `failover`, `fallback_pick`, `account_routing`, `catalog_refresh`, `retry_after`, `attempt_tracker`, `request_compression`), `alpha-provider-{anthropic,openai,gemini,openrouter,bedrock,copilot,antigravity,cursor,grok-build}[-runtime]`, `alpha-provider-metadata`, `alpha-provider-env`, `alpha-provider-doctor` | **Implemented** (multi-provider CLI) | Desktop reads only 6 hardcoded env-var rows; no custom OpenAI-compatible provider builder persisted in config; no native desktop entries for Mistral, LM Studio, Groq, Together AI, or Fireworks AI; no live connection test / model discovery IPC. |
| **MCP & Tools** | `alpha-base/src/mcp/` (`protocol.rs` `McpConfig` with `"servers"` + alias `"mcpServers"`, `manager.rs`, `pool.rs`, `client.rs`), `alpha-app-core/src/tool/` (`Tool` trait, `Registry`), `alpha-codemode`, `alpha-tool-core`, `alpha-tool-types` | **Implemented** | **P0 bug in Desktop:** `desktop/src-tauri/src/lib.rs` reads/writes `"mcpServers"` only (ignores `"servers"` and silently overwrites BOM/malformed `mcp.json`). |
| **ALPHA VISION & DeskDive Audit** | `crates/alpha-vision` (`#![forbid(unsafe_code)]`, clean-room Rust inspired by `lymvista/DeskDive` v0.3.0 `MIT OR Apache-2.0` per [ALPHA_VISION_ARCHITECTURE_AND_LICENSING.md](./ALPHA_VISION_ARCHITECTURE_AND_LICENSING.md)), `alpha-sys::windows::desktop` (Win32 GDI capture, `WDA_EXCLUDEFROMCAPTURE`, `SendInput`, physical takeover detection), `alpha-voice`. **SkyDive search:** no separate SkyDive implementation exists in the repo; only DeskDive is audited in `docs/ALPHA_VISION_ARCHITECTURE_AND_LICENSING.md`. | **Implemented** (capture, safety FSM, stdio MCP, HTTP UI) | No OCR, no Windows UI Automation (UIA) accessibility tree inspection, no semantic element grounding, no clipboard/app-launch/window-management actions, no permission profiles (`read-only`/`approval-required`/`trusted`), no automatic `Observe -> Verify` loop. Desktop has **5 live JSON field mismatches** + **P0 `409 Conflict` bug** in `vision_confirm`. |
| **Storage, Persistence & Memory** | `alpha-storage` (`active_pids`, `session_lease`, atomic writes), `alpha-base/src/model_usage.rs` (SQLite), `alpha-base/src/recent_session_index.rs` (SQLite), `alpha-base/src/auth/{cursor,status_cache}.rs` (SQLite), `alpha-base/src/swarm_traffic.rs` (`swarm-traffic.json`), `alpha-app-core/src/server/swarm_persistence.rs` (`~/.alpha/state/swarm/*.json` with `members: Vec`), `alpha-embedding`, `alpha-memory-types`, `alpha-compaction-core` | **Implemented** | Desktop reads `state/swarm/*.json` `members` as a JSON object (dropping all real agents), doesn't read `swarm-traffic.json`, counts dead `active_pids` without liveness checks, stores API keys in **plaintext** `desktop-secrets.env` (disconnected from `alpha`), and shares one `.tmp` extension in `write_json_atomic`. |
| **Security & Safety** | `alpha-command-risk` (`gate`, `paths`, `tokenize`), `alpha-vision/src/safety.rs` (`SafetyController`, unforgeable `PhysicalApprovalToken`, Double-Escape stop, sensitive app blocking), `alpha-sys` (`unsafe` isolation ratchet), `desktop/src-tauri` `is_sensitive_path` + `canonicalize` traversal checks | **Implemented** (core) | Plaintext `desktop-secrets.env` needs Windows Credential Manager / OS keyring migration; onboarding modal misstates `"encrypted/write-only"`; `vision_confirm` must reject non-2xx replies; `vision_local_only` must sync to runtime; no `tauri-plugin-dialog` or exit child-process cleanup. |
| **Desktop Shell & UI** | `desktop/` (React 19, TypeScript, Vite 6, Tailwind v4, Framer Motion, Geist Sans/Mono, Tauri 2, 7 pages, 7 React Bits components), `alpha-gpui-components` (separate workspace crate, unused by `desktop/`) | **Implemented** (MVP shell) | **P0 build bug:** `desktop/src-tauri/Cargo.toml` `cdylib` fails on Windows `gnullvm` (`129,720 > 65,535` exports). Composer UX reconstruction in progress. Missing Model Studio, Agent Studio, Orchestration Studio, Workflow Builder, and Execution Monitor pages. |

### 1.2 Native Windows QA Baseline Findings (From `desktop/NATIVE_QA_REPORT.md`)

All remediation prerequisites to land before/during Phases 1–3:

1. **P0:** Remove desktop `cdylib`/`staticlib` on Windows `gnullvm` (`Cargo.toml`) and enable `bundle.active: true` for installers.
2. **P0:** Fix `mcp.json` schema (`"servers"` + alias `"mcpServers"`), strip UTF-8 BOM, fail loudly instead of overwriting malformed JSON.
3. **P0:** Check HTTP status in `vision_confirm` / `vision_set_mic` (never report success on `409 Conflict` or silently ignore `VoiceMode::TextOnly`).
4. **P1:** Fix 5 `ALPHA VISION` field mismatches (`audit_tail`, `active_lease.owner_agent_id`, `last_stop_reason`, `pending_confirmation.summary`, `windows[].is_foreground`) and sync `vision_local_only` / approval / mic policy.
5. **P1:** Replace plaintext `desktop-secrets.env` with OS keyring/DPAPI + daemon env wiring and correct onboarding copy.
6. **P1:** Parse `PersistedSwarmState.members` as array (`Vec`), validate `active_pids` liveness, read `swarm-traffic.json`.
7. **P1:** Fix Windows `launch_terminal_in_project` (`-WorkingDirectory` ignored by PowerShell 5.1; use `.current_dir(&dir)`).
8. **P1:** Decouple `get_runtime_overview` honesty & `refreshAll()` from blocking on the 3s Vision HTTP probe.
9. **P1:** Add `tauri-plugin-dialog` for real OS file/folder pickers.

---

## 2. Target Platform Architecture

```mermaid
flowchart TB
  subgraph UI["Desktop Frontend (React 19 + TypeScript + Vite + Tauri 2)"]
    HOME["Home & Prompt Composer"]
    PROJ["Projects & Workspace"]
    MODELS_UI["Model Studio & Provider Manager"]
    AGENT_UI["Agent Studio & Execution Monitor"]
    FLOW_UI["Orchestration Studio / Workflow Builder"]
    VISION_UI["ALPHA VISION Control Center"]
    ACT_UI["Activity & Settings"]
  end

  subgraph TAURI["Tauri 2 Host (desktop/src-tauri, #![forbid(unsafe_code)])"]
    IPC["Typed IPC Commands & Event Stream"]
    KEYRING["OS Secret Store Adapter (DPAPI/CredMan, Keychain, Secret Service)"]
    DIALOG["Native File/Folder Dialog Plugin"]
    PIPE["Daemon Named-Pipe / Unix-Socket Client"]
    SIDECAR["Managed Child Lifecycle (RunEvent::Exit cleanup)"]
  end

  subgraph CORE["ALPHA CORE (Rust Workspace Daemon)"]
    ORCH["Orchestrator & Workflow Engine"]
    SCHED["AdaptiveScheduler + DAG Validator (alpha-plan)"]
    SWARM["Agent Registry & Comms (alpha-swarm-core)"]
    RT["Agent Runtime & Interrupts (alpha-agent-runtime)"]
    RISK["Command Risk Gate (alpha-command-risk)"]
    MCP["MCP Client Pool (alpha-base/src/mcp)"]
  end

  subgraph MODELS["ALPHA MODELS (alpha-provider-core + adapters)"]
    REG["Model Registry & Capability Matrix"]
    ROUTER["Intelligent Router (policy + privacy aware)"]
    ADAPT["Native & OpenAI-Compatible Adapters"]
  end

  subgraph VISION["ALPHA VISION (crates/alpha-vision + alpha-sys)"]
    SAFE["Independent SafetyController + PhysicalApprovalToken"]
    PERCEPT["Capture + UIA/AX + OCR + Grounding"]
    ACTION["Typed Action Executor + Verify Loop"]
    VMCP["Vision Stdio MCP & Local HTTP API"]
  end

  subgraph STORE["Local Persistence (~/.alpha)"]
    SQLITE["SQLite (usage, session index, checkpoints)"]
    JSON["Atomic JSON/TOML (mcp.json, state/swarm, swarm-traffic, workflows, agents)"]
  end

  UI <--> IPC
  IPC --> KEYRING
  IPC --> DIALOG
  IPC <--> PIPE
  IPC --> SIDECAR
  PIPE <--> ORCH
  ORCH --> SCHED
  SCHED --> SWARM
  SWARM --> RT
  RT --> RISK
  RT --> MCP
  RT --> ROUTER
  ROUTER --> REG
  REG --> ADAPT
  RT --> VMCP
  VMCP --> SAFE
  SAFE --> PERCEPT
  SAFE --> ACTION
  CORE <--> STORE
  MODELS <--> STORE
```

---

## 3. Data Flows & Security Boundaries

### 3.1 Security Boundaries

```mermaid
flowchart LR
  WEB["WebView2 UI (Untrusted Rendering)"] -->|"Typed Tauri IPC + CSP"| HOST["Tauri Host (Validation & Path/Secret Gate)"]
  HOST -->|"Write-only Secret API"| VAULT["OS Credential Vault"]
  HOST -->|"NDJSON over Named Pipe / UDS"| DAEMON["alpha Daemon"]
  DAEMON -->|"Allowlisted Tools + CommandRisk"| TOOLS["Workspace & MCP Servers"]
  DAEMON -->|"Outbound HTTPS (no secret logs)"| LLMS["Remote/Local Model Providers"]
  DAEMON -->|"Unforgeable PhysicalApprovalToken required"| VSAFE["ALPHA VISION SafetyController"]
  VSAFE -->|"Win32 / X11 / Wayland / macOS"| OS["Operating System Desktop"]
```

- **Hard rule 1 — Independent Vision Safety:** No LLM, MCP tool, or workflow node may bypass `SafetyController` or mint a `PhysicalApprovalToken`.
- **Hard rule 2 — Secret Isolation:** API keys are write-only from the UI, stored in OS-native credential storage (Windows Credential Manager / DPAPI, macOS Keychain, Linux Secret Service), never echoed back over IPC, and never logged.
- **Hard rule 3 — Explicit Routing Privacy:** `local_only` / restricted routing policies forbid silent fallback to a cloud provider.
- **Hard rule 4 — Workspace & MCP Trust:** All file reads enforce `canonicalize()` + `starts_with(&root)` + sensitive-file redaction. MCP servers are read/written using `"servers"` with strict schema validation and per-agent tool allowlists.
- **Hard rule 5 — Unsafe Isolation:** `unsafe` OS FFI remains confined to `crates/alpha-sys`. `crates/alpha-vision` and `desktop/src-tauri` maintain `#![forbid(unsafe_code)]`.

### 3.2 Observe–Understand–Plan–Validate–Act–Verify Loop (ALPHA VISION)

```mermaid
stateDiagram-v2
  [*] --> Idle
  Idle --> Observing: observe() / workflow step
  Observing --> Planning: frame + UIA tree + OCR
  Planning --> Validating: typed DesktopAction
  Validating --> Reviewing: destructive / policy gate
  Reviewing --> Executing: PhysicalApprovalToken (human)
  Reviewing --> Paused: denied
  Validating --> Executing: allowed by profile
  Executing --> Verifying: post-action observe()
  Verifying --> Idle: expected delta confirmed
  Verifying --> Paused: delta mismatch / retry limit
  Executing --> Paused: physical takeover detected
  Verifying --> Stopped: Double-Escape / Emergency Stop
  Executing --> Stopped: Double-Escape / Emergency Stop
  Paused --> Idle: resume()
  Stopped --> Idle: explicit reset()
```

---

## 4. Phased Implementation Plan (Dependency-Aware)

Each phase ships independently with build, test, and honest status reporting before advancing.

| Phase | Goal | Key Deliverables | Depends On |
|---|---|---|---|
| **Phase 0 (Done)** | Audit & architecture baseline | `docs/ALPHA_PLATFORM_ARCHITECTURE.md`, `desktop/NATIVE_QA_REPORT.md` | — |
| **Phase 0.5 (Now)** | Stabilize composer & P0 Windows fixes | Reconstructed `PromptComposer.tsx` (portal popovers, 4-res QA); follow-up P0 patch (`Cargo.toml` `cdylib`, `mcp.json`, `vision_confirm`, 5 Vision fields) | Phase 0 |
| **Phase 1 — ALPHA MODELS** | Universal provider & model registry | Extend `alpha-provider-core` catalog with Mistral, LM Studio, Groq, Together AI, Fireworks AI; custom OpenAI-compatible provider config + validation; connection probe & model discovery; OS keyring secret storage; typed Tauri IPC | Phase 0.5 P0 fixes |
| **Phase 2 — ALPHA CORE** | Unified orchestration & workflow engine | Windows Named Pipe client in `desktop/src-tauri`; parse `members: Vec` + `swarm-traffic.json`; persisted Agent Studio specs; DAG Workflow Engine nodes (`Start`, `Agent`, `Planner`, `Research`, `Code`, `Vision`, `MCP Tool`, `Condition`, `Parallel`, `Merge`, `Review`, `Approval`, `Retry`, `End`); cycle validation; checkpoints/recovery; capability- & privacy-aware routing | Phase 1 |
| **Phase 3 — ALPHA VISION** | Controlled desktop intelligence | Windows UI Automation (UIA) tree adapter in `alpha-sys`; OCR adapter; visual grounding & bounding-box targeting; clipboard/app-launch/window-mgmt actions; screen-diff `Observe -> Verify` loop; permission profiles (`read-only`, `approval-required`, `trusted`); Linux X11/Wayland & macOS parity plans | Phase 2 + P0 Vision fixes |
| **Phase 4 — Desktop Studios** | Extend React 19 + Tauri 2 UI | Add Model Studio, Provider Manager, Agent Studio, Orchestration Studio / Visual Workflow Builder, Execution Monitor, and upgraded ALPHA VISION Control Center while preserving Geist monochrome + `#648BFF` design system and existing 7 pages | Phases 1–3 |
| **Phase 5 — Security & Performance** | Hardening & bounded execution | IPC input validation, MCP trust scopes, prompt-injection boundaries, backpressure / bounded event queues, duplicate-submit guards, `RunEvent::Exit` child cleanup, structured redacted logging, panic hook | Phases 1–4 |
| **Phase 6 — Automated Testing** | End-to-end verification | Rust unit/integration tests for adapters, routing, DAG scheduler, recovery, MCP, Vision safety; Vitest/Playwright UI tests; live provider tests when credentials exist; native Windows Tauri test suite | Phases 1–5 |
| **Phase 7 — Documentation** | Complete platform docs | `docs/ALPHA_MODELS.md`, `docs/ALPHA_CORE.md`, `docs/ALPHA_VISION.md`, `docs/AGENT_CONFIGURATION.md`, `docs/WORKFLOW_BUILDER.md`, `docs/SECURITY_MODEL.md`, `docs/PROVIDER_ADAPTERS.md`, updated `README.md` | Phases 1–6 |

---

## 5. Module Reuse Strategy (No Duplication)

- **Reuse `alpha-provider-core`** rather than introducing a second Rust LLM client in `desktop/src-tauri`.
- **Reuse `alpha-plan` & `alpha-swarm-core`** for DAG validation, cycle detection, `AdaptiveScheduler`, `TaskCheckpoint`, and `WorktreePolicy`; wrap them with Workflow node types instead of duplicating scheduling logic.
- **Reuse `alpha-transport`** for Windows Named Pipe / Unix Domain Socket communication from the Tauri host to the `alpha` daemon.
- **Reuse `alpha-base/src/mcp`** parsing conventions (`"servers"` with `"mcpServers"` alias) in Desktop.
- **Reuse `alpha-vision` & `alpha-sys`** for all OS desktop capture/input/safety logic; never reimplement input injection inside the Tauri host or frontend.
- **Reuse `desktop/src/components/ui` & `react-bits`** (`AgentGate`, `AgentRelay`, `ContextMeter`, `KeyReveal`, `LatticeLoader`, `SwipeRow`, `FuseButton`) across the upcoming Studios.

---

## 6. Key Architectural Decisions & Trade-offs

- **Daemon-owned orchestration vs. Tauri-owned orchestration:** Keep orchestration inside the `alpha` daemon so CLI, TUI, SDK, and Desktop share one durable runtime and zero execution logic is duplicated.
- **Portal popovers over native `<select>`:** WebView2 native `<select>` popups cannot show capability badges, search inputs, or consistent monochrome styling across DPI scales; portaled React popovers avoid clipping inside sticky/overflow containers.
- **Windows-first ALPHA VISION with trait adapters:** Win32 GDI/DWM/UIA + `SendInput` ship first; Linux Wayland honestly reports synthetic-input restrictions rather than attempting insecure workarounds.
- **No `alpha-gpui-components` migration:** `desktop/` already runs React 19 + Tauri 2 cleanly with `0` console errors; keeping one desktop UI stack avoids splitting effort.
