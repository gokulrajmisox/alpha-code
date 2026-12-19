# ALPHA CODE — Agent Harness Test & Verification Report

**Date:** 2026-12-19  
**Toolchain:** `rustc 1.100.1` (`stable-x86_64-pc-windows-gnullvm`), Node `v24.15.0`, Tauri `2.13.1`  
**Isolation:** All mutating and E2E tests ran against isolated temporary `ALPHA_HOME` and `WEBVIEW2_USER_DATA_FOLDER` directories (real `%USERPROFILE%\.alpha` was never modified).

---

## 1. Automated Rust Unit & Integration Test Results

### `alpha-memory` (`cargo test --offline --config "build.rustc-wrapper=''" -p alpha-memory`)
- **Result:** `7 passed; 0 failed`
  - Unit (`executions::tests`): `schema_v3_persists_executions_events_and_reconciles_stale_runs ... ok` (`0.02s`)
  - Integration (`memory_integration_tests.rs`): `6 passed; 0 failed` (`0.08s`)

### `desktop/src-tauri` (`cargo test --offline --config "build.rustc-wrapper=''" --manifest-path desktop/src-tauri/Cargo.toml --lib`)
- **Result:** `45 passed; 0 failed; 0 ignored` (`0.23s`)
  - Includes all 23 pre-existing desktop tests + `execution_types::tests` (2) + **all 20 mandatory deterministic lifecycle integration tests** (`execution_tests::test_01` through `test_20`):

| # | Test Name | Scenario | Status |
|---|---|---|---|
| 1 | `test_01_simple_question_completes_and_stops` | Simple prompt returns final response, stops, 1 terminal event, 0 active | PASS |
| 2 | `test_02_single_tool_call_and_complete` | Single tool call executes, result fed back, completes | PASS |
| 3 | `test_03_multiple_sequential_tool_calls` | Sequential tool calls execute in order and complete | PASS |
| 4 | `test_04_multi_agent_dag_synthesis` | Multi-agent DAG (`planner` → `coder` → `reviewer`) synthesizes only after dependencies complete; persists 3 `execution_agents` | PASS |
| 5 | `test_05_finish_reason_stop` | `finish_reason=stop` transitions cleanly to `COMPLETED` | PASS |
| 6 | `test_06_finish_reason_tool_calls` | `finish_reason=tool_calls` runs requested tool and resumes | PASS |
| 7 | `test_07_finish_reason_length_preserves_output_with_warning` | `finish_reason=length` preserves partial output and emits truncation warning | PASS |
| 8 | `test_08_stop_during_streaming` | Stop during active stream propagates `InterruptSignal`, transitions to `CANCELLED`, clears live table | PASS |
| 9 | `test_09_stop_during_tool_execution` | Stop during slow tool call cancels immediately, transitions to `CANCELLED` | PASS |
| 10 | `test_10_tool_exceeds_timeout` | Tool exceeding timeout transitions to `TIMED_OUT` with clear reason | PASS |
| 11 | `test_11_provider_returns_429` | HTTP 429 retries with bounded backoff honoring `Retry-After` and recovers | PASS |
| 12 | `test_12_provider_returns_500_bounded_retries` | HTTP 500 exhausts `max_retries=2` (3 attempts total) and fails cleanly | PASS |
| 13 | `test_13_provider_mid_stream_drop` | Real loopback HTTP SSE server drops body without `finish_reason` / `[DONE]` → `FAILED` | PASS |
| 14 | `test_14_identical_tool_call_loop_protection` | 3 consecutive identical tool calls trigger `BUDGET_EXCEEDED` loop guard | PASS |
| 15 | `test_15_exceeds_max_iterations` | Iteration cap (`2`) triggers `BUDGET_EXCEEDED` cleanly | PASS |
| 16 | `test_16_app_close_shutdown_and_startup_reconcile` | Graceful `shutdown_all()` cancels active run; simulated crash `RUNNING` row reconciles to `FAILED` preserving partial output | PASS |
| 17 | `test_17_two_independent_conversations` | Two separate sessions run concurrently with isolated records and outputs | PASS |
| 18 | `test_18_rapid_duplicate_run_suppressed` | Rapid identical Run calls return existing execution with `deduplicated=true` | PASS |
| 19 | `test_19_child_agent_failure_propagates` | Required child agent auth failure propagates to parent `FAILED` and records child `FAILED` in SQLite | PASS |
| 20 | `test_20_completion_vs_cancel_race_single_immutable_terminal` | Concurrent completion vs cancellation yields exactly 1 immutable terminal state and 0 leaked tasks | PASS |

---

## 2. Compilation & Build Verification

| Check | Command | Result |
|---|---|---|
| Core crate compile | `cargo check --offline --config "build.rustc-wrapper=''" -p alpha-app-core` | PASS (`0` errors; 38 pre-existing warnings) |
| Frontend typecheck | `cd desktop && npm run typecheck` | PASS (`0` errors) |
| Frontend production bundle | `cd desktop && npm run build` | PASS (`8.28s`, 8,164 modules) |
| Desktop native release binary | `cargo build --offline --release --config "build.rustc-wrapper=''" --manifest-path desktop/src-tauri/Cargo.toml --features tauri/custom-protocol` | PASS (`1m 19s`, `0` errors) |

---

## 3. Native Windows WebView2 E2E Verification

Executed `suite_harness_e2e.mjs` against the newly built `desktop/src-tauri/target/release/alpha-code-desktop.exe` wired to a real loopback OpenAI-compatible SSE server (`local-mock`) in an isolated temp `ALPHA_HOME`:

```json
{
  "clickedRun": true,
  "promptCompletedAndStopCleared": true,
  "stopCancelledAndRestoredRun": true,
  "persistedCount": 2,
  "eventsPersisted": 8,
  "consoleErrors": [],
  "exceptions": [],
  "mockRequests": 2,
  "dismissedOnboarding": true
}
```
- **Stderr output:** `0` bytes (`STDERR_LEN=0`).
- **Verified UI behavior:** Real prompt submission streams output, finishes in `COMPLETED`, removes **Stop**, restores **Run**; slow stream shows **Stop**, clicking **Stop** cancels the real HTTP SSE stream into `CANCELLED`, removes **Stop**, restores **Run**; both executions and events persist in SQLite v3.

---

## 4. Known Limitations & Items Requiring Live Credentials

- **Live cloud LLM verification** (OpenAI, Anthropic, Google Gemini, Hugging Face Inference Providers, Z.AI GLM, NaraRouter, OpenRouter, DeepSeek, Mistral, Groq, Together, Fireworks) and **live local Ollama / LM Studio** were not exercised against external APIs because no live cloud API keys or running Ollama server are present on this host.
- **Installed NSIS bundle:** The pre-existing installed app at `C:\Users\gokul\AppData\Local\ALPHA CODE` still contains the `4d18eb1` build until repackaged with `WebView2Loader.dll` and reinstalled (the freshly built release binary lives at `desktop/src-tauri/target/release/alpha-code-desktop.exe`).
- **Unsigned installer:** No code-signing certificate is configured in `Cert:\CurrentUser\My`.
