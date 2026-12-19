# ALPHA CODE — Benchmark & Verification Report

**Date:** 2026-12-18  
**Platform:** Windows (`x86_64-pc-windows-gnullvm`, `rustc 1.100.1`, unoptimized `dev` test profile)

---

## 1. Phase 9 Scaling & Latency Benchmarks

Measured directly by `test_12_long_running_swarm_stability_and_performance_benchmark` in `crates/alpha-swarm-core/tests/alpha_harness_suite.rs` (unoptimized `dev` profile):

| Operation | Workload | Measured Wall Time | Memory Bound |
|---|---|---|---|
| `AdaptiveScheduler::schedule_wave` | 200 DAG tasks across 64 workers | **26,007 µs** (~26.0 ms) | Zero heap retention outside wave output |
| `SwarmCommHub::publish` | 1,200 messages + idempotency dedup | **4,453 µs** (~3.7 µs/msg) | Bounded feed (`<= 512`), dedup ring (`<= 1024`), artifacts (`<= 256`) |
| `AgentSupervisor::sweep` | 64 supervised agents | **36 µs** (~0.56 µs/agent) | Bounded checkpoints (`<= 32/agent`) |

---

## 2. Architecture Capabilities Summary

| Capability | Single-Agent / Static Baseline | ALPHA CODE |
|---|---|---|
| Product Identity | Legacy single-session CLI | `alpha`, `~/.alpha/`, `ALPHA_*` |
| Orchestration | Static `VersionedPlan`, manual `assign_task`/`assign_next` | Dynamic `decompose_task` with optimistic CAS, critical-path `AdaptiveScheduler`, capability matching, auto-spawn recommendations |
| Agent Runtime | Root-only fan-out, stall watchdog | Bounded hierarchical delegation (`max_depth`, `max_children`, permission monotonicity), execution budgets, heartbeats, timeouts, checkpoints |
| Communication | DMs, channels, subtree broadcasts | Typed task events, structured reports, versioned knowledge artifacts, conflict proposals, FIFO seq & idempotency dedup |
| Collaboration | Optimistic post-hoc `FileTouchService` | Pre-edit intent tracking, exclusive/shared file & symbol leases, diff inspection, non-mutating `git merge-tree` validation |
| Quality Gate | Self-reported worker completion | 5 independent verifier roles (`CodeReviewer`, `QaEngineer`, `SecurityAuditor`, `PerformanceAnalyst`, `IntegrationVerifier`), self-verification rejected, auto corrective tasks |
| Resilience | Snapshot persistence + dead-assignee salvage | Exponential backoff + jitter, dead-letter queue, idempotent execution claims, checkpoint resumption prompts, non-orphaning coordinator restart recovery |
| TUI Control Center | Inline gallery + info widgets | Native 8-view keyboard-navigable Control Center (`Overview`, `Agents`, `DAG`, `Comms`, `Explorer`, `Git`, `Recovery`, `Analytics`) |

---

## 3. Verification Summary

- `cargo test --config "build.rustc-wrapper=''" -p alpha-tui-render -p alpha-swarm-core -p alpha-plan -p alpha-protocol -p alpha-env -p alpha-build-meta -p alpha-config-types -p alpha-agent-runtime --lib` — **100% pass** (including 68/68 in `alpha-tui-render`, 29/29 in `alpha-swarm-core`, 28/28 in `alpha-plan`, 113/113 + 1 ignored in `alpha-protocol`, 34/34 in `alpha-config-types`, 10/10 in `alpha-build-meta`, 6/6 in `alpha-agent-runtime`, 2/2 in `alpha-env`).
- `cargo test --config "build.rustc-wrapper=''" -p alpha-swarm-core --test alpha_harness_suite -- --nocapture` — **12/12 pass** covering all Phase 10 scenarios including real Git `merge-tree` conflict detection.
- `cargo check --config "build.rustc-wrapper=''" --all-targets` and `cargo build --config "build.rustc-wrapper=''" --bin alpha` — **exited 0**.
