# ALPHA CODE — Agent Execution Troubleshooting

## Quick Diagnostics

1. **Execution fails immediately with `No configured API key, local model endpoint, or compiled alpha binary`:**
   - Open **Settings → Models & providers** and save an API key in the OS credential vault, **or** start a local server (Ollama at `127.0.0.1:11434` / LM Studio at `127.0.0.1:1234/v1`).
   - Run **Probe** on the provider to verify reachability without exposing credentials.

2. **Execution fails with HTTP 429 / Quota exceeded:**
   - The harness retries `429` up to `max_retries` (default `2`) honoring `Retry-After` (capped at `5s` per backoff step in the desktop harness).
   - Quota exhaustion (e.g., Gemini free-tier quota reached) requires switching providers/models or updating billing.

3. **Execution stops with `BUDGET_EXCEEDED` and `Loop protection triggered`:**
   - A tool was invoked `3` consecutive times with identical JSON arguments.
   - Click **View Details** to inspect the repeated tool call in the event timeline, refine the prompt, or switch to a more capable tool-calling model.

4. **Execution stops with `BUDGET_EXCEEDED` and `maximum agent iterations`:**
   - The model hit `max_iterations` (`20`). Partial output is preserved. Use **Continue** with a narrower instruction.

5. **Execution shows `COMPLETED` with truncation warning (`finish_reason=length`):**
   - The model hit its output token cap. Click **Continue** to start a linked continuation execution carrying the previous partial output.

6. **Execution fails with `Stream closed unexpectedly before finish_reason`:**
   - The remote server dropped the SSE/NDJSON connection mid-response. The harness retries within `max_retries` and otherwise preserves partial output with `FAILED`.

7. **Execution fails on app launch with `Execution interrupted when ALPHA CODE Desktop closed or restarted`:**
   - Expected startup reconciliation: an earlier session terminated before reaching a terminal state. Partial output is preserved. Click **Retry** to re-run safely.

8. **Check logs without leaking secrets:**
   - Desktop log: `%USERPROFILE%\.alpha\logs\` (secrets are automatically redacted).
   - Execution SQLite DB: `%USERPROFILE%\.alpha\memory\alpha-memory.db` (tables `execution_runs`, `execution_events`, `execution_agents`).
   - Never share raw `.env` files, `desktop-secrets.env`, or API keys in bug reports.

9. **Environment Overrides for CLI (`alpha run`):**
   - `ALPHA_MAX_ITERATIONS` (default `20`)
   - `ALPHA_MAX_TOOL_CALLS` (default `40`)
   - `ALPHA_MAX_IDENTICAL_TOOL_CALLS` (default `3`)
   - `ALPHA_EXECUTION_TIMEOUT_SECS` (default `900`)
   - `ALPHA_TOOL_TIMEOUT_SECS` (default `60` auto-bg / `300` receipt-required)
   - `ALPHA_MAX_OFFLINE_WAIT_SECS` (default `120`)
   - `ALPHA_RUN_AUTO_POKE_MAX_TURNS` (default `20`)
