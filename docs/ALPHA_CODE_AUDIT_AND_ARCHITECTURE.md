# ALPHA CODE — Architecture & Codebase Blueprint

**Target Identity:** **ALPHA CODE** (`alpha`, `.alpha/`, `ALPHA_*`, *"Autonomous Intelligence. Collaborative Engineering."*)  
**Audit Date:** 2026-12-18  

---

## 1. Complete Rust Workspace Map

The workspace (`Cargo.toml`) comprises **96+ workspace member crates** under `crates/`, the root crate (`src/`), and two in-tree forked ratatui crates under `vendor/ratatui-alpha/`:

- **Compilation Spine (Layered for Fast Incremental Rebuilds):**
  - `crates/alpha-base` — Core session, persistence, usage, provider registry, memory, config, and storage orchestration.
  - `crates/alpha-app-core` — Agent execution loop, tool registry (`tool/`), daemon server (`server/`), headless runner, swarm coordination, and serverless runtime.
  - `crates/alpha-tui` — Terminal UI (`tui/`), info widgets, swarm gallery, onboarding, and `video_export`.
  - Root crate (`src/main.rs`, `src/lib.rs`, `src/cli/`) — CLI argument parsing (`clap`), startup dispatch, and binaries (`alpha`, `alpha-harness`, `test_api`, plus `dev-bins` benchmarks).
- **Swarm, Planning & Runtime Leaf Crates:**
  - `crates/alpha-swarm-core` — `SwarmRole`, `SwarmLifecycleStatus`, `SwarmMemberRecord`, `ChannelIndex`, `recent_output_tail`, `format_structured_completion_report`, `normalize_completion_report`, `completion_notification_with_lane_plan`, `validate_swarm_tldr`.
  - `crates/alpha-plan` — `PlanItem`, `VersionedPlan`, `SwarmTaskProgress`, `PlanGraphSummary`, `TaskControlAction`, DAG cycle detection (`cycle_item_ids`), unblocked/ready resolution, and Mermaid plan rendering (`mermaid.rs`).
  - `crates/alpha-agent-runtime` — `SoftInterruptMessage`, `SoftInterruptSource`, `SoftInterruptQueue`, `InterruptSignal` (epoch-guarded `AtomicBool` + `tokio::sync::Notify`), `BackgroundToolSignal`, `GracefulShutdownSignal`.
  - `crates/alpha-protocol` — Wire protocol (`Request`, `ServerEvent`, `NotificationType`, `CommDeliveryMode`, `HistoryBase`, `comm_format.rs`).
  - `crates/alpha-task-types`, `crates/alpha-todo-policy`, `crates/alpha-config-types`, `crates/alpha-storage`, `crates/alpha-env`, `crates/alpha-sdk` (including `worktrees.rs`).
- **Presentation & Platform Leaf Crates:**
  - `crates/alpha-tui-render` (`swarm_gallery.rs`, `swarm_tiles.rs`, `chrome.rs`, `layout.rs`), `crates/alpha-tui-core`, `crates/alpha-tui-markdown`, `crates/alpha-tui-mermaid`, `crates/alpha-tui-messages`, `crates/alpha-tui-anim`, `crates/alpha-tui-style`.
  - `vendor/ratatui-alpha/ratatui-core` & `ratatui-widgets` — In-tree patched `ratatui` tuned for per-frame hot paths.
- **Provider & Sandbox Crates:**
  - `alpha-provider-{anthropic,openai,gemini,bedrock,copilot,openrouter,antigravity}` + `*-runtime` crates.
  - `crates/alpha-codemode` — Embedded QuickJS sandbox (`rquickjs`), gated off on FreeBSD and `x86_64-pc-windows-gnullvm` where prebuilt bindings are absent.

---

## 2. Existing Swarm Implementation (`docs/SWARM_ARCHITECTURE.md`)

Per `docs/SWARM_ARCHITECTURE.md`, legacy `swarm-deep` (`task_graph`, `expand_node`, `complete_node`, `inject_gap`) was **removed**. The current architecture is:

- **One-Level Fan-Out (Root-Only Spawning):** Root session (depth 0) spawns workers; `report_back_to_session_id` encodes the parent edge. When a mid-tree member leaves, children are reparented to their live grandparent or coordinator.
- **Single Per-Swarm Coordinator Slot:** Only one root session per `swarm_id` holds the coordinator slot for `VersionedPlan` mutations (`propose_plan`, `approve_plan`, `reject_plan`, `assign_task`, `assign_next`, `task_control`).
- **Automatic Worker Output:** When an owned worker finishes a prompted turn, the server captures `recent_assistant_output_tail_after` and forwards it to the owning coordinator via `completion_notification_with_lane_plan`.
- **Key Modules:** `crates/alpha-swarm-core/src/lib.rs`, `crates/alpha-app-core/src/server/swarm.rs`, `comm_session.rs`, `comm_control.rs`, `comm_plan.rs`, `tool/communicate.rs`, `swarm_todo_link.rs`.

---

## 3. Server-Side Swarm State & Session Lifecycle

- **In-Memory State (`crates/alpha-app-core/src/server/state.rs`):**
  - `SwarmState` holds `Arc<RwLock<...>>` maps for `members` (`SwarmMember`), `swarms_by_id`, `plans` (`VersionedPlan`), and `coordinators`.
  - `SwarmRuntime` provides a logical per-swarm snapshot.
- **Session Creation & Revival:**
  - `server/headless.rs` (`create_headless_session`) forks the provider, creates a `Registry` (with `HeadlessMemoryScope::RealProject` for swarm workers vs `IsolatedTest` for debug admin), inherits model/auth route and reasoning effort, enables inline output tap when `SwarmSpawnMode::Inline`, and registers `SoftInterruptQueue` + `BackgroundToolSignal`.
  - `server/comm_session.rs` (`spawn_swarm_agent`) handles `Visible`/`Auto`/`Headless`/`Inline` modes, serializes admission per swarm via `spawn_admission_lock`, and dispatches initial turns.
  - `server/worker_revive.rs` restores headless workers from disk when an agent is not currently loaded in memory.
- **Capacity & Reaping (`server/swarm.rs`):**
  - Hard cap `MAX_SWARM_MEMBERS = 1000` plus configurable `agents.swarm_max_concurrent_agents`.
  - Terminal members (`completed`, `done`, `failed`, `stopped`, `crashed`, `closed`, `disconnected`) do not consume spawn capacity; idle spawned workers are reaped after `ALPHA_SWARM_IDLE_WORKER_REAP_SECS` (default 30 min).

---

## 4. Communication Tools & Notification Delivery

- **Tool Surface (`crates/alpha-app-core/src/tool/communicate.rs`):** Single unified `communicate` / `swarm` tool dispatching `Request::Comm*` variants over IPC (`crates/alpha-protocol/src/wire.rs`).
- **Delivery Modes (`CommDeliveryMode`):** `Notify` (soft interrupt at next safe point without cancelling), `Interrupt` (urgent soft interrupt), `Wake` (starts a turn if idle; default for DMs).
- **Routing (`server/client_comm_message.rs`):**
  - **DMs:** Target by `session_id` or unique `friendly_name`; supports cross-swarm DMs via `to_swarm=<label|id>` (`swarm_labels.rs`).
  - **Broadcasts:** Subtree-scoped for workers; whole-swarm for coordinators.
  - **Channels:** `ChannelIndex` in `alpha-swarm-core` (bidirectional `by_swarm_channel` / `by_session`).
- **Non-Interrupting Injection (`alpha-agent-runtime`):** `SoftInterruptQueue` (`Arc<Mutex<Vec<SoftInterruptMessage>>>`) is drained at safe turn boundaries without cancelling active tool execution.
- **File Activity Coalescing (`server/file_activity.rs`):** Peer file edits are folded into a single `PendingFileActivityNotice` per recipient (up to 12 entries) with `SoftInterruptSource::FileActivity`, reporting `+A-R`, line ranges, and overlap flags without leaking diffs.

---

## 5. Task Assignment & Plan Structures

- **Plan Model (`crates/alpha-plan/src/lib.rs`):**
  - `PlanItem`: `id`, `content`, `status`, `priority` (`high`/`urgent`/`p0`, `medium`/`normal`/`p1`, `low`/`p2`), `subsystem`, `file_scope`, `blocked_by`, `assigned_to`.
  - `VersionedPlan`: `items` (capped at `MAX_PLAN_ITEMS = 1024`), monotonic `version`, `participants`, and `task_progress: HashMap<String, SwarmTaskProgress>` (timestamps, heartbeat/checkpoint counts, `dead_assignee_reclaims`).
- **DAG Validation & Scheduling:**
  - `plan_cycle_error` (`server/comm_plan.rs`) rejects cyclic `blocked_by` graphs via `cycle_item_ids`.
  - `comm_control.rs` guards against double assignment (`active_assignment_conflict`), resolves least-loaded ready workers (`assignment_loads`, `assignment_affinities_for_task`), and supports `TaskControlAction::{Start, Wake, Resume, Retry, Reassign, Replace, Salvage}`.
  - Single-coordinator mutation ownership is enforced via `swarm_coordinators`.

---

## 6. Git Worktree Management

- **`crates/alpha-sdk/src/worktrees.rs`:** Blocking Git worktree helpers (`list` via `git worktree list --porcelain -z`, `create` via `git worktree add -b <branch> -- <path> HEAD` into `<repo>-worktrees/<url-encoded-branch>`). Rejects invalid branch names, symlinks, and existing destinations; never force-resets.
- **Gap:** Worktree creation/assignment is not yet deeply integrated into server-side swarm coordination, file-ownership leases, or automated diff/merge validation for overlapping worker scopes.

---

## 7. Headless Execution

- Headless workers run in-process inside the daemon (`server/headless.rs` + `comm_session.rs`), sharing `SharedMcpPool` and `Provider` (forked per agent) for low per-session RAM overhead (~3.3 MB additional per README benchmarks).
- `TurnEventChannel` routes live status, `output_tail`, and turn completion back to `SwarmMember` and `SwarmTaskProgress`.

---

## 8. TUI Rendering & Event Handling

- **`crates/alpha-tui` & `crates/alpha-tui-render`:**
  - `info_widget.rs` / `info_widget_swarm_background.rs` / `info_widget_swarm_gallery.rs` render the swarm info widget and inline worker gallery (`GalleryMember`, `GalleryTodo`, `GalleryToolIntent`).
  - `ui_onboarding.rs` renders the first-run welcome screen and lozenge pill controls.
  - `ratatui-alpha` + `opt-level = 3` profile overrides for `alpha-tui-anim`, `alpha-fuzzy`, `ratatui`, `cosmic-text`, `pulldown-cmark`, and `serde_json` keep frame times and input latency low.

---

## 9. Concurrency & Recovery Mechanisms

- **Idempotent Mutations (`server/swarm_mutation_state.rs`):** `SwarmMutationRuntime` + disk-persisted `PersistedSwarmMutationState` prevent TOCTOU double-spawns and double-assignments across retries/reconnects, plus `STOPPED_DIR` and `DEPARTED_DIR` markers for `await_members`.
- **Durable Swarm Snapshots (`server/swarm_persistence.rs`):** Per-swarm `SWARM_OPERATION_LOCKS` and `SWARM_FILE_LOCKS` serialize snapshots to `~/.alpha/state/swarm/<id>.json` (moving to `~/.alpha/state/swarm/<id>.json`), with 7-day dormant plan GC.
- **Stall Watchdog (`server/swarm_watchdog.rs`):** Detects `running` workers silent for `swarm_stall_after_secs` with no active tool, notifies the owner once per episode, and optionally sends a soft-interrupt nudge.
- **Dead-Assignee Salvage (`server/swarm.rs`):** `salvage_plan_assignments_of` requeues non-terminal tasks held by dead workers up to `MAX_DEAD_ASSIGNEE_RECLAIMS`.
- **Cancel Safety (`alpha-agent-runtime`):** `InterruptSignal` uses monotonic `epoch` + `reset_if_epoch` so deferred resets never erase concurrent `Esc`/`Ctrl+C` cancels.

---

## 10. Architectural Limitations & Phase 0 / Phases 2–10 Implementation Plan

### Key Limitations Identified
1. **Static Plan Only:** `VersionedPlan` requires manual `propose_plan` / `assign_task` / `assign_next`; no adaptive task decomposition, automatic critical-path parallel dispatch, or priority-weighted runtime rebalancing.
2. **Bounded Runtime Controls:** No explicit per-agent execution budget (token/cost/turn/time caps), configurable hierarchical delegation depth/permission policy, or exponential-backoff retry/dead-letter queue.
3. **Optimistic File Tracking Only:** `FileTouchService` detects post-hoc file/line overlaps, but lacks pre-edit read/write intent leases, symbol-level conflict detection, automated diff/merge validation, or worktree integration ownership.
4. **No Independent Quality Gate:** Workers can mark tasks complete without independent verification (reviewer, QA, security, performance, integration verifier).
5. **TUI Control Center:** Current TUI has an inline gallery and basic info widgets, but lacks dedicated multi-tab/multi-view control center panels (DAG view, comms feed, session explorer, git integration, failure/recovery monitor, token analytics).

### Module-by-Module Implementation Plan
- **Phase 0 (Rebranding):** `Cargo.toml`, `crates/alpha-build-meta`, `crates/alpha-env` (`ALPHA_*` <-> `ALPHA_*` alias layer), `crates/alpha-storage` (`~/.alpha/` + safe migration from `~/.alpha/`), `src/main.rs`, `src/cli/args.rs`, `crates/alpha-swarm-core`, `crates/alpha-tui/src/tui/ui_onboarding.rs`, `README.md`, `.github/workflows/`.
- **Phases 2 & 3 (Orchestration & Runtime):** Extend `crates/alpha-plan` (DAG scheduler, priority queue, execution budgets, retry/backoff metadata, dead-letter state) and `crates/alpha-swarm-core` (agent capabilities, hierarchical delegation policy, health/heartbeat/budget structs); wire adaptive orchestrator & supervisor loop in `crates/alpha-app-core/src/server/`.
- **Phase 4 (Communication Engine):** Extend `crates/alpha-protocol` (`NotificationType`, typed task events, structured completion reports, shared artifacts, conflict proposals) and `crates/alpha-app-core/src/server/client_comm_message.rs` (ordered topic/scoped delivery).
- **Phase 5 (Collaborative Coding Engine):** Extend `crates/alpha-app-core/src/server/file_touch_service.rs` & new `collaboration.rs` (file intent tracking, leases, symbol conflict detection, worktree integration & merge validation using `alpha-sdk/src/worktrees.rs`).
- **Phase 6 (Autonomous Quality Engine):** New quality-gate module in `crates/alpha-app-core/src/server/quality_gate.rs` + role presets (`reviewer`, `qa`, `security`, `performance`, `integrator`) that run automated checks (`cargo check/test/clippy`) and generate corrective tasks before completion.
- **Phase 7 (Resilience):** Extend `swarm_persistence.rs`, `swarm_watchdog.rs`, and `alpha-plan` with checkpoint restoration, exponential backoff, dead-letter handling, automatic worker replacement, and recovery audit trails.
- **Phase 8 (TUI Redesign):** Extend `crates/alpha-tui-render` and `crates/alpha-tui` with a lightweight, keyboard-navigable 8-view Multi-Agent Control Center overlay/panel.
- **Phases 9 & 10 (Performance & Verification):** Event-driven benchmarks, memory/latency assertions, and comprehensive integration tests across all multi-agent scenarios.
