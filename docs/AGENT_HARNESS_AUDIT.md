# ALPHA CODE — Agent Harness & Execution Lifecycle Audit

**Date:** 2026-12-19  
**Repository:** `D:\alpha-code-main` (branch `main` @ `4d18eb1`)  
**Reported Symptom:** *"when i enter the prompt just running not stoping"*

---

## 1. Existing Architecture Summary

ALPHA CODE currently has **two separate execution pathways** that were not synchronized through a single authoritative lifecycle:

1. **Desktop Shell Pathway (`desktop/` + `desktop/src-tauri/`):**
   - `HomePage.tsx` submits prompts via `alphaIpc.submitPrompt(...)` → `desktop/src-tauri/src/lib.rs::submit_prompt`.
   - `submit_prompt` spawns a detached OS subprocess (`alpha run --no-update [--model <m>] <prompt>`) writing combined stdout/stderr into `<alpha_home>/logs/desktop-tasks/task-<uuid>.log`, stores `Child` in `AppState.running_tasks`, and spawns a `500ms` exit-watcher thread.
   - `desktop/src/lib/app-store.tsx` holds a single global `activeTaskId: string | null`.
   - `PromptComposer.tsx` switches the primary action from **Run** to **Stop** whenever `submitting || activeTaskId`.
   - `desktop/src-tauri/src/provider_registry.rs` defines 11 built-in providers plus custom OpenAI-compatible entries in `desktop-providers.json`, and `secret_store.rs` stores API keys in the OS keyring (`dev.alphacode.desktop`) with read-only fallback to legacy `desktop-secrets.env`.
   - `desktop/src-tauri/src/daemon_client.rs` communicates with a live `alpha serve` daemon over Windows Named Pipes (`alpha://daemon-event`).
   - `crates/alpha-memory` already provides a production SQLite WAL+FTS5 store (`alpha-memory.db`) with versioned `schema_migrations` (currently v2), integrity checks, and backup/restore.

2. **Core CLI / Daemon Pathway (`src/cli/` + `crates/alpha-app-core/` + `crates/alpha-agent-runtime/`):**
   - `alpha run` routes to `src/cli/commands.rs::run_single_message_command` → `run_single_message_with_agent` → `run_single_message_command_plain_with_auto_poke` / `capture` / `ndjson`.
   - Single-turn agent execution lives in `crates/alpha-app-core/src/agent/turn_loops.rs` (`run_turn_observed`) and `turn_streaming_mpsc.rs` (`run_reserved_turn_streaming_mpsc`).
   - Existing reusable primitives:
     - `crates/alpha-agent-runtime/src/lib.rs` — `InterruptSignal` (epoch-guarded `AtomicBool` + `tokio::sync::Notify` eliminating lost-wakeup races, `#![deny(unsafe_code)]`).
     - `crates/alpha-app-core/src/turn_cancel_registry.rs` — RAII process-global turn cancel registration (`ActiveTurnGuard`).
     - `crates/alpha-app-core/src/running_tool_registry.rs` — RAII active-tool tracking.
     - `crates/alpha-app-core/src/agent/response_recovery.rs` — bounded `MAX_CONTEXT_LIMIT_RETRIES=5`, `MAX_INCOMPLETE_CONTINUATION_ATTEMPTS=3`, `MAX_EMPTY_POST_TOOL_CONTINUATION_ATTEMPTS=5`, `MAX_MALFORMED_TOOL_CALL_ROUNDS=3`.
     - `crates/alpha-app-core/src/agent/tool_handoff.rs` — foreground budget handoff to background task manager.
     - `crates/alpha-provider-core/` — `Provider` trait, `ModelCapabilities`, `is_guardrail_stop_reason`, `recovery`.

---

## 2. Verified Root Causes (Line-Level Evidence)

### RC-1 (CRITICAL — Directly reproduces the user's "stuck running, never stopping" bug)
**Desktop never emits or consumes task terminal events, and `Stop` refuses to clear exited tasks.**

- `desktop/src-tauri/src/lib.rs:1460-1518` — The exit-watcher thread polls `child.try_wait()` every `500ms` and only calls `append_activity(...)` on exit. It emits **no** Tauri event to React (`app_handle.emit(...)` is never called).
- `desktop/src/lib/app-store.tsx:126` — `activeTaskId` is plain React state (`useState<string | null>(null)`), with zero listener for task completion/failure and zero reconciliation on startup or refresh.
- `desktop/src/pages/HomePage.tsx:160-164` — Immediately after `setActiveTaskId(res.task_id)`, the app navigates away (`openProject` or `setRoute("agents")`), hiding the composer and any status feedback.
- `desktop/src/pages/HomePage.tsx:175-182` — `handleStop` executes `if (res.ok) setActiveTaskId(null);`. When `alpha run` has already exited (which happens quickly on missing credentials or quota errors), `stop_submitted_task` returns `Ok({ ok: false, message: "Task pid-... is not running..." })` (`lib.rs:1542-1546`). Because `res.ok` is `false`, `activeTaskId` is **never** cleared, locking `PromptComposer.tsx:616` on **Stop / Running** forever until app restart.
- **Confirmed from local sanitized task logs** (`%USERPROFILE%\.alpha\logs\desktop-tasks\`, inspected read-only without printing secrets):
  - `task-fa1d79ec8a1b49e8b5c4f6aa8f97d112.log`: `Error: No credentials configured for provider auto-detection.`
  - `task-5125dca4156b45db8073fb674bd1a99b.log`: `Error: Gemini streamGenerateContent failed ... "You exceeded your current quota..."`
  - Both subprocesses exited rapidly with errors, yet the desktop UI stayed permanently on `Stop` with neither the final answer nor the error displayed.

### RC-2 (HIGH) — Unbounded `alpha run` Auto-Poke Loop
- `src/cli/commands/todo_followup.rs:13-27` — `run_command_auto_poke_max_turns()` returns `None` (unlimited) when `ALPHA_RUN_AUTO_POKE_MAX_TURNS` is unset or invalid.
- `src/cli/commands.rs:2559-2673` (plain) and `2688+` (capture/ndjson) loop indefinitely while incomplete todos or follow-ups keep triggering.

### RC-3 (HIGH) — Unbounded Turn Loop & Missing Execution Budgets in `alpha-app-core`
- `crates/alpha-app-core/src/agent/turn_loops.rs:60` — `'turn_loop: loop` has:
  - No maximum agent iteration cap.
  - No maximum total tool-call cap.
  - No consecutive identical tool-call loop guard (a model repeating the same valid tool call loops forever).
  - No total wall-clock execution timeout.
- Existing recovery counters (`context_limit_retries`, `incomplete_continuations`, `empty_post_tool_continuations`, `malformed_tool_call_rounds`) reset when a request opens a stream or executes one valid tool call, allowing indefinite oscillation.

### RC-4 (HIGH) — Unbounded Offline Network Recovery Wait
- `crates/alpha-app-core/src/network_retry.rs:449-490` — `NetworkRecoveryTracker::wait_for_recovery` loops indefinitely when `probe_connectivity()` (`gstatic.com/generate_204`, `cp.cloudflare.com/generate_204`) returns `false` (for example on airgapped machines, corporate firewalls, or localhost-only Ollama setups). Only manual cancellation exits the loop.

### RC-5 (HIGH) — Missing Hard Tool Timeout & Child Process-Tree Kill
- `crates/alpha-app-core/src/agent/tool_handoff.rs:89-132` — When `requires_receipt` is true (`batch`, `codemode`, `sdk`, `remote_exec`), `auto_background` is `false`, so there is **no** timeout bounding tool execution at all.
- `desktop/src-tauri/src/lib.rs:1554` — `stop_submitted_task` calls `child.kill()`, which on Windows calls `TerminateProcess` only on `alpha.exe`, leaving spawned shell/MCP child processes orphaned.
- `desktop/src-tauri/src/lib.rs:1397-1428` — `submit_prompt` does not set `stdin(Stdio::null())`, does not stream incremental stdout/stderr, and does not enforce a wall-clock timeout on the spawned child.

### RC-6 (MEDIUM) — No Authoritative Execution State Machine, Persistence, or Startup Recovery
- Desktop tracks only an ephemeral `HashMap<String, Child>` keyed by `pid-<pid>`.
- No unique `ExecutionId`, no validated state transitions, no immutable terminal states, no SQLite persistence of executions/events/partial outputs, no cancel-vs-completion race arbitration, no duplicate-submit guard, and no startup reconciliation of interrupted executions.
- Switching away from `HomePage` loses prompt/response context; there is no independent per-conversation execution tracking.

### RC-7 (MEDIUM) — Incomplete Provider Adapter & Secret Injection Coverage
- `desktop/src-tauri/src/secret_store.rs:7-17` — `SUPPORTED_PROVIDER_ENVS` only forwards 9 hardcoded env vars (`ANTHROPIC_API_KEY`, `OPENAI_API_KEY`, `GEMINI_API_KEY`, `OPENROUTER_API_KEY`, `DEEPSEEK_API_KEY`, `MISTRAL_API_KEY`, `GROQ_API_KEY`, `TOGETHER_API_KEY`, `FIREWORKS_API_KEY`). It omits `HF_TOKEN` (Hugging Face Inference Providers), `ZAI_API_KEY` (Z.AI GLM), `NARAROUTER_API_KEY` (NaraRouter), and custom provider `env_var` values from `desktop-providers.json`.
- `desktop/src-tauri/src/provider_registry.rs` lacks built-in registry specs for Hugging Face Inference Providers, Z.AI GLM, and NaraRouter, and has no direct streaming `ProviderAdapter` HTTP engine for deterministic lifecycle execution inside the desktop harness.
- `PromptComposer.tsx:321` blocks `Run` whenever `alpha` binary is missing on `PATH`, even if an HTTP/local provider is configured.

### RC-8 (LOW) — `response_recovery.rs` `length` Auto-Continuation Policy
- `crates/alpha-app-core/src/agent/response_recovery.rs:20-33` automatically treats `length` / `max_tokens` as an internal continuation prompt up to 3 times. For single-shot or budgeted executions, truncation should be explicitly classified and surfaced with partial output preserved when continuation would violate budgets or user expectations.

---

## 3. Reproduction Steps

1. Launch `ALPHA CODE` Desktop (pre-fix `4d18eb1`).
2. Ensure no valid provider quota/credentials exist (or submit any prompt that errors or exits quickly, or finishes quickly).
3. Type a prompt on **Home** and click **Run**.
4. Observe the app immediately navigates to Workspace/Agents while `activeTaskId` stays set.
5. Return to **Home**: the composer shows **Stop** even though `alpha.exe` has already exited (visible in `desktop-tasks/task-*.log` and Task Manager).
6. Click **Stop**: a warning toast says *"Task pid-... is not running or was not started in this desktop session"*, yet the **Stop** button **remains stuck permanently**.

---

## 4. Affected Modules

| Module | Issue(s) |
|---|---|
| `desktop/src-tauri/src/lib.rs` | RC-1, RC-5, RC-6 |
| `desktop/src-tauri/src/secret_store.rs` | RC-7 |
| `desktop/src-tauri/src/provider_registry.rs` | RC-7 |
| `desktop/src-tauri/Cargo.toml` | Reuse `alpha-agent-runtime` |
| `crates/alpha-memory/src/schema.rs` (+ new `executions.rs`) | RC-6 (SQLite migration v3) |
| `crates/alpha-app-core/src/agent/turn_loops.rs` | RC-3 |
| `crates/alpha-app-core/src/network_retry.rs` | RC-4 |
| `crates/alpha-app-core/src/agent/tool_handoff.rs` | RC-5 |
| `src/cli/commands/todo_followup.rs` | RC-2 |
| `desktop/src/lib/{types,ipc,app-store}.tsx/.ts` | RC-1, RC-6 |
| `desktop/src/components/shell/PromptComposer.tsx` | RC-1, RC-7 |
| `desktop/src/pages/{HomePage,ActivityPage,AgentsPage,SettingsPage}.tsx` | RC-1, RC-6, RC-7 |

---

## 5. Required Architecture & Fixes

1. **Core Bounds:** Bound `alpha run` auto-poke default (`20` turns), bound `turn_loops.rs` (iterations, total tool calls, consecutive identical tool calls, wall-clock timeout), bound `network_retry.rs` offline wait (`120s` default).
2. **SQLite Migration v3 (`crates/alpha-memory`):** Add `execution_runs`, `execution_events`, and `execution_agents` tables to the existing WAL SQLite database with startup reconciliation of stale non-terminal executions.
3. **Authoritative Execution Harness (`desktop/src-tauri/src/`):**
   - `execution_types.rs` — validated state machine, immutable terminal states, budgets, metrics, roles, normalized finish reasons & error classes.
   - `provider_adapter.rs` — normalized `ProviderAdapter` supporting streaming SSE/NDJSON, tool calling, finish reasons, usage metrics, timeouts, cancellation, retries with exponential backoff+jitter, capability detection & graceful fallbacks (OpenAI-compatible, Hugging Face Inference Providers, Z.AI GLM, NaraRouter, Anthropic, Google Gemini, OpenAI, Ollama, LM Studio, local OpenAI-compatible, custom).
   - `execution_tools.rs` — schema-validated, workspace-bounded, permission-checked, timeout-bounded tool executor with process-tree cleanup on Windows.
   - `execution_harness.rs` — single authoritative `ExecutionManager` owning the 9-step workflow, duplicate-submit guard, structured `InterruptSignal` cancellation tree, multi-agent DAG orchestration (7 roles with semaphore concurrency cap), cancel-vs-completion race safety, structured `alpha://execution-event` emitter (secret-redacted), and safe CLI fallback wrapper (`Stdio::null()`, `--ndjson`, timeout, process-tree kill) for legacy CLI-only routes.
4. **Desktop UI Synchronization:** Event-driven `alpha://execution-event` listener with bounded buffers, per-session execution tracking, concise backend-confirmed progress stages, `RUN` / `STOP` / `RETRY` / `CONTINUE` / `VIEW ACTIVITY` / `VIEW DETAILS` controls, and automatic clearing when terminal events arrive.
5. **Deterministic Test Suite:** Mock-provider integration tests covering all 20 mandatory scenarios (`TEST 1` through `TEST 20`).

---

## 6. Risks & Dependencies

- **Zero new external crates:** Reuse `alpha-agent-runtime`, `alpha-memory` (`rusqlite` bundled), `reqwest` (`Response::chunk()` for incremental SSE with no extra feature flags), `tokio`, `chrono`, `uuid`, `serde_json`.
- **Offline Cargo builds:** Always pass `--offline --config "build.rustc-wrapper=''"` on Windows.
- **No live cloud credentials in test environment:** Deterministic mock HTTP servers verify the real HTTP/SSE adapters, state transitions, retries, timeouts, and cancellation; live cloud verification remains documented as requiring user credentials or local Ollama.
- **No mutation of user `~/.alpha`:** All tests run against isolated temporary `ALPHA_HOME` directories.
- **Preservation of security posture:** `#![forbid(unsafe_code)]` preserved in `desktop/src-tauri` and `alpha-memory`; `#![deny(unsafe_code)]` preserved in `alpha-agent-runtime`; workspace boundary checks and secret redaction enforced across event persistence and logs.
