# ALPHA CODE — Execution Lifecycle Specification

## 1. Authoritative State Machine

Every user prompt creates a unique `ExecutionId` (`exec-<uuid>`) scoped to a `SessionId` (`sess-...`).

```mermaid
stateDiagram-v2
    [*] --> CREATED
    CREATED --> QUEUED
    QUEUED --> INITIALIZING
    INITIALIZING --> RUNNING
    INITIALIZING --> FAILED
    RUNNING --> THINKING
    THINKING --> TOOL_CALLING
    THINKING --> FINALIZING
    TOOL_CALLING --> WAITING_FOR_TOOL
    WAITING_FOR_TOOL --> RUNNING
    WAITING_FOR_TOOL --> TOOL_CALLING
    WAITING_FOR_TOOL --> FINALIZING
    RUNNING --> FINALIZING
    FINALIZING --> COMPLETED
    RUNNING --> FAILED
    THINKING --> FAILED
    TOOL_CALLING --> FAILED
    WAITING_FOR_TOOL --> FAILED
    RUNNING --> CANCELLED
    THINKING --> CANCELLED
    TOOL_CALLING --> CANCELLED
    WAITING_FOR_TOOL --> CANCELLED
    RUNNING --> TIMED_OUT
    THINKING --> TIMED_OUT
    WAITING_FOR_TOOL --> TIMED_OUT
    RUNNING --> BUDGET_EXCEEDED
    THINKING --> BUDGET_EXCEEDED
    TOOL_CALLING --> BUDGET_EXCEEDED
```

### Invariants

1. **Single immutable terminal state:** Terminal states are `COMPLETED`, `FAILED`, `CANCELLED`, `TIMED_OUT`, and `BUDGET_EXCEEDED`. Once entered, no transition out is permitted in either memory (`ExecutionStatus::can_transition_to`), SQLite (`WHERE status NOT IN (...)`), or the frontend store.
2. **Idempotent terminal writes:** Concurrent completion and cancellation arbitrate under `LiveExecution`'s mutex; the first terminal writer wins, emits exactly one terminal event, and removes the execution from the live table.
3. **Fail-fast initialization:** Missing credentials, invalid provider configs, or missing CLI fallback fail in `INITIALIZING` → `FAILED` without entering `RUNNING`.
4. **Duplicate suppression:** Rapid identical submissions `(session_id, prompt, project_id, model, mode, client_request_id)` while active or within `2s` return the existing execution record with `deduplicated: true`.

## 2. Default Execution Budgets

| Parameter | Default | Config Field / Env |
|---|---:|---|
| Maximum agent iterations | `20` | `budget.max_iterations` / `ALPHA_MAX_ITERATIONS` |
| Maximum tool calls | `40` | `budget.max_tool_calls` / `ALPHA_MAX_TOOL_CALLS` |
| Maximum parallel agents | `4` | `budget.max_parallel_agents` |
| Individual tool timeout | `60s` | `budget.tool_timeout_secs` / `ALPHA_TOOL_TIMEOUT_SECS` |
| Model request timeout | `180s` | `budget.model_timeout_secs` |
| Total execution timeout | `900s` (15 min) | `budget.total_timeout_secs` / `ALPHA_EXECUTION_TIMEOUT_SECS` |
| Automatic retries | `2` | `budget.max_retries` |
| Consecutive identical tool calls | `3` | `budget.max_consecutive_identical_tool_calls` / `ALPHA_MAX_IDENTICAL_TOOL_CALLS` |
| No-progress rounds | `3` | `budget.max_no_progress_rounds` |
| Delegation depth | `2` | `budget.max_delegation_depth` |

## 3. Finish-Reason Semantics

| Provider Raw Reason | Normalized `FinishReason` | Harness Action |
|---|---|---|
| `stop`, `end_turn`, `completed` | `Stop` | If no tool calls and text present → `FINALIZING` → `COMPLETED`. If empty → retryable `EmptyOutput`. |
| `tool_calls`, `tool_use`, `function_call` | `ToolCalls` | Validate schema, check permissions/budget/loop guard, execute with timeout, resume loop. |
| `length`, `max_tokens`, `max_output_tokens` | `Length` | Preserve partial text, attach truncation warning, finish `COMPLETED` (`stop_reason="length"`) so user can press **Continue**. |
| `content_filter`, `safety`, `recitation`, `refusal` | `ContentFilter` | Stop explicitly with `FAILED` (`content_filter`) preserving safe prefix. |
| EOF without finish reason | `Incomplete` | Classify as `StreamDropped`, retry within budget; otherwise preserve partial output and fail explicitly. |

## 4. Structured Event Envelope

Emitted on Tauri channel `alpha://execution-event` and persisted in SQLite `execution_events`:

- `execution.created`
- `execution.started`
- `execution.planning`
- `execution.model.requested`
- `execution.model.streaming` (throttled every ~60ms)
- `execution.tool.requested`
- `execution.tool.started`
- `execution.tool.completed`
- `execution.tool.failed`
- `execution.agent.started`
- `execution.agent.completed`
- `execution.budget.warning`
- `execution.cancellation.requested`
- `execution.finalizing`
- `execution.completed`
- `execution.failed`
- `execution.cancelled`
- `execution.timed_out`
- `execution.state.transition`

Each event carries `execution_id`, `session_id`, `agent_id`, `event_type`, monotonic `sequence_number`, RFC 3339 `timestamp`, `status`, and secret-redacted `payload`.

## 5. Startup Reconciliation

On app launch (`get_or_init_execution_manager`), `AlphaMemoryEngine::reconcile_stale_executions` finds every non-terminal row left in `execution_runs` or `execution_agents` from a prior crash/close, transitions it to `FAILED` (`stop_reason="interrupted_restart"`), preserves `output_text`, and appends an `execution.failed` event. Destructive tool calls are never automatically resumed.
