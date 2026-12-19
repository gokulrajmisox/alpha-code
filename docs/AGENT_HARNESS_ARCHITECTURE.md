# ALPHA CODE — Agent Harness Architecture

## 1. Design Goals

ALPHA CODE Desktop's Agent Harness replaces ad-hoc subprocess spawning (`alpha run` with no completion events) with a single authoritative, deterministic execution engine built inside the existing Rust workspace:

- **Single source of truth:** `ExecutionManager` owns lifecycle state, cancellation tokens, budgets, retries, persistence, and event fan-out.
- **Zero duplicate execution engines:** Reuses `alpha-agent-runtime::InterruptSignal`, `alpha-memory` SQLite WAL storage (schema v3), `provider_registry.rs`, `secret_store.rs`, `agent_profiles.rs`, and `alpha run` (only as a supervised CLI fallback when an OAuth/CLI-only route is selected).
- **Lightweight & zero new external crates:** Streaming SSE/NDJSON uses `reqwest::Response::chunk().await`; persistence extends the existing `rusqlite` database in `alpha-memory`.
- **Memory-safe & secret-safe:** `#![forbid(unsafe_code)]` in `desktop/src-tauri` and `crates/alpha-memory`; `#![deny(unsafe_code)]` in `crates/alpha-agent-runtime`. Secret redaction runs before SQLite writes, logs, and UI event emission.

## 2. Layered Component Diagram

```mermaid
flowchart TB
    subgraph UI["React 19 + TypeScript Desktop UI"]
        HP["HomePage + PromptComposer"]
        EP["ExecutionPanel (RUN/STOP/RETRY/CONTINUE)"]
        ACT["ActivityPage + AgentsPage"]
        ST["AppStore (alpha://execution-event listener)"]
    end

    subgraph IPC["Tauri 2 Typed IPC Layer (lib.rs)"]
        CMD["start_execution / cancel_execution / retry_execution / continue_execution / list_executions / get_execution_detail / list_execution_sessions"]
        LEG["submit_prompt / stop_submitted_task (backwards-compat wrappers)"]
    end

    subgraph CORE["Authoritative Rust Harness (desktop/src-tauri/src/)"]
        EM["ExecutionManager (execution_harness.rs)"]
        ET["State Machine & Budgets (execution_types.rs)"]
        PA["ProviderAdapter Harness (provider_adapter.rs)"]
        TE["ToolExecutor (execution_tools.rs)"]
        PR["Provider Registry & Secret Store"]
        CLI["Supervised `alpha run` Fallback (Stdio::null + timeout + taskkill)"]
    end

    subgraph SHARED["Shared Workspace Crates"]
        AR["alpha-agent-runtime (InterruptSignal)"]
        AM["alpha-memory (SQLite WAL Schema v3)"]
        AC["alpha-app-core / src/cli (Hard bounds on turn_loops, network_retry, auto_poke)"]
    end

    HP --> CMD
    EP --> CMD
    CMD --> EM
    LEG --> EM
    EM --> ET
    EM --> PA
    EM --> TE
    EM --> CLI
    EM --> AR
    EM --> AM
    PR --> PA
    EM -. "alpha://execution-event" .-> ST
    ST --> EP
    ST --> ACT
    CLI --> AC
```

## 3. Module Responsibilities

| File | Responsibility |
|---|---|
| `desktop/src-tauri/src/execution_types.rs` | `ExecutionStatus` transition graph, `ExecutionBudget`, `ExecutionMetrics`, `ExecutionRole`, `FinishReason`, `HarnessError`, `ExecutionRecord`, `ExecutionEvent`, `ExecutionAgentRecord`, `ExecutionDetail`, `StartExecutionInput`. |
| `desktop/src-tauri/src/provider_adapter.rs` | Normalized `ProviderAdapter` trait with `OpenAiCompatibleAdapter`, `AnthropicAdapter`, `GeminiAdapter`, `OllamaAdapter`, incremental SSE/NDJSON streaming, timeouts, cancellation, error classification, and `Retry-After` parsing. |
| `desktop/src-tauri/src/execution_tools.rs` | `ToolExecutor` trait + `WorkspaceToolExecutor` (`read_file`, `list_dir`, `search_files`, `git_status`, `git_diff`, `write_file`, `run_command`), JSON schema validation, workspace boundary checks, mode/role permissions, timeouts, and Windows `taskkill /T /F` process-tree cleanup. |
| `desktop/src-tauri/src/execution_harness.rs` | `ExecutionManager`: duplicate-submission suppression, 9-step prompt workflow, retry with bounded exponential backoff + jitter, identical-tool-call loop protection, no-progress detection, structured `InterruptSignal` cancellation tree, multi-agent DAG orchestration, atomic idempotent terminalizer, CLI fallback supervisor, and startup stale-execution reconciliation. |
| `crates/alpha-memory/src/schema.rs` & `executions.rs` | SQLite WAL schema v3 migration (`execution_runs`, `execution_events`, `execution_agents`), secret redaction, immutable terminal SQL guards, session summaries, and `reconcile_stale_executions()`. |
| `crates/alpha-app-core/src/agent/turn_loops.rs` | Hard iteration (`ALPHA_MAX_ITERATIONS=20`), tool-call (`ALPHA_MAX_TOOL_CALLS=40`), identical-tool-call streak (`ALPHA_MAX_IDENTICAL_TOOL_CALLS=3`), and wall-clock timeout (`ALPHA_EXECUTION_TIMEOUT_SECS=900`) bounds for core CLI/daemon turns. |
| `crates/alpha-app-core/src/network_retry.rs` | Bounded offline wait deadline (`ALPHA_MAX_OFFLINE_WAIT_SECS=120`) preventing infinite stalls when connectivity probes fail. |
| `crates/alpha-app-core/src/agent/tool_handoff.rs` | Hard tool timeout (`ALPHA_TOOL_TIMEOUT_SECS`, default `60s` / `300s` for receipt-requiring tools) when auto-backgrounding does not apply. |
| `src/cli/commands/todo_followup.rs` | Default `ALPHA_RUN_AUTO_POKE_MAX_TURNS=20` instead of unbounded `None`. |

## 4. Multi-Agent Orchestration

- Ordinary single prompts run on the lightweight single-agent path (zero unnecessary fan-out).
- When `multi_agent: true` is requested, `ExecutionManager::run_multi_agent_dag` executes role nodes (`Planner`, `Researcher`, `Coder`, `Reviewer`, `Tester`, `Debugger`, `Executor`):
  - Per-agent provider, model, tool allowlist, and role system prompt.
  - Dependency DAG resolution (synthesis executes only after required dependencies finish).
  - Parallelism bounded by `tokio::sync::Semaphore(max_parallel_agents)` (default `4`).
  - Parent execution owns every child `InterruptSignal` so cancellation or required child failure cascades immediately.
  - Child statuses persist in `execution_agents` and surface in `get_execution_detail`.

## 5. Security Boundaries

- Workspace tools canonicalize paths and reject `..`, root prefixes, and symlinks escaping the selected workspace.
- `review` (Plan) mode disables `write_file` and `run_command`.
- API keys live exclusively in the OS keyring (`dev.alphacode.desktop`) or process env/read-only legacy fallback, never in SQLite, logs, or frontend state.
- `execution_events` payloads and `error_message` fields pass through `redact_secrets` before persistence and IPC emission.
- Startup reconciliation never auto-resumes potentially destructive tool calls left behind by a crash.
