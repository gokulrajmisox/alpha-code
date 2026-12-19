# Agents & Swarm Orchestration

ALPHA CODE runs single-agent and coordinated multi-agent sessions inside the
shared daemon (`crates/alpha-app-core/src/server/`). See
[SWARM_ARCHITECTURE.md](SWARM_ARCHITECTURE.md) for historical design context
and [ALPHA_CODE_BENCHMARK_AND_VERIFICATION.md](ALPHA_CODE_BENCHMARK_AND_VERIFICATION.md)
for measured local benchmark output.

## Key Crates & Server Bridges

| Component | Path | Responsibility |
| --- | --- | --- |
| Swarm core | `crates/alpha-swarm-core/src/{lib,runtime,comms,collab,quality,resilience}.rs` | Member records, channel index, `AgentSupervisor`, `SwarmCommHub`, file intents, `QualityEngine`, backoff/DLQ |
| Planning & DAG | `crates/alpha-plan/src/{lib,orchestrator,mermaid}.rs` | `VersionedPlan` (capped at `1024` items), cycle detection, `decompose_task`, `AdaptiveScheduler`, Mermaid export |
| Execution runtime | `crates/alpha-agent-runtime/src/lib.rs` | `SoftInterruptQueue`, epoch-guarded `InterruptSignal`, `BackgroundToolSignal`, graceful shutdown |
| Wire protocol | `crates/alpha-protocol/` | `Request`, `ServerEvent`, `NotificationType`, `CommDeliveryMode` |
| Server bridges | `crates/alpha-app-core/src/server/{swarm,orchestrator,comm_engine,collab_engine,quality_engine,resilience,swarm_persistence,swarm_watchdog,worker_revive}.rs` | Live swarm registry, admission control, persistence, watchdog, salvage |
| Tool surface | `crates/alpha-app-core/src/tool/communicate.rs` | Unified `communicate` / `swarm` tool dispatching `Request::Comm*` |

## Topology & Coordination Rules

- **Root-only one-level fan-out:** Root session (depth `0`) spawns workers;
  `report_back_to_session_id` defines ownership and reparenting on exit.
- **Single per-swarm coordinator slot:** One root session per `swarm_id` mutates
  the shared `VersionedPlan` (`propose_plan`, `approve_plan`, `reject_plan`,
  `assign_task`, `assign_next`, `task_control`), preventing concurrent plan
  corruption.
- **Legacy `swarm-deep` removed:** `task_graph`, `expand_node`,
  `complete_node`, and `inject_gap` are no longer part of the runtime.
- **Bounded supervision:** `ServerOrchestrator` applies `SupervisorConfig`
  limits from `config.agents` (`max_depth`, `max_children_per_agent`,
  `max_total_agents`, default token budgets, heartbeat timeout, stall window).

## Communication Delivery Modes (`CommDeliveryMode`)

| Mode | Behavior |
| --- | --- |
| `Notify` | Queued in `SoftInterruptQueue` and delivered at next safe turn boundary (never cancels active tools) |
| `Interrupt` | Urgent soft interrupt at next safe point |
| `Wake` | Starts a turn immediately if the target agent is idle (default for DMs) |

Supports direct messages (by `session_id` or friendly name, including
cross-swarm routing), subtree/swarm broadcasts, channels (`ChannelIndex`), and
coalesced file-activity notices (`server/file_activity.rs`).

## Independent Quality Gate (`server/quality_engine.rs`)

`ServerQualityEngine` wraps `QualityEngine` to enforce non-self-verified
completion and run asynchronous verification commands (`cargo check`,
`cargo test`, `clippy`). On failure, `QualityEngine::inject_corrective_tasks`
appends follow-up tasks back into the `VersionedPlan`.

## Vision Specialist Profiles (`crates/alpha-vision/src/agents.rs`)

`alpha-vision` defines specialist profiles (`VisionObserver`, `DesktopOperator`,
`BrowserQaAgent`, `UiInspector`, `VerificationAgent`) and a DAG workflow builder
operating under the same `SafetyController` lease.

## Current Gaps / Partial Wiring

- **TUI Control Center:** `crates/alpha-tui-render/src/control_center.rs` defines
  9 tabs (`Overview` through `Vision`), but `crates/alpha-tui/src/tui/control_center.rs`
  currently maps keys `1`–`8` only and is not yet wired into the main TUI loop.
- **Git worktree automation:** `crates/alpha-sdk/src/worktrees.rs` provides safe
  worktree helpers; deeper server-side automatic merge/worktree ownership is
  ongoing.
