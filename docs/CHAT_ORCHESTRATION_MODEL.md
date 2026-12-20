# Chat Orchestration Model

ALPHA CODE separates **single-turn chat execution** from **multi-agent orchestrated execution** inside one deterministic Rust runtime (`desktop/src-tauri/src/execution_harness.rs` + `desktop/src-tauri/src/orchestration_config.rs`).

## 1. Persistence

Stored atomically (BOM-safe) at `<alpha_home>/desktop-orchestration.json`. Contains **no secrets or API keys**:

- `orchestrator_provider_id` / `orchestrator_model_id` — optional explicit Orchestrator Model override. When unset, follows the active chat model.
- `assignment_mode` — `"single"` | `"per_agent"` | `"auto"`.
- `preset` — `"minimal"` | `"standard"` | `"full"` | `"custom"`.
- `disabled_agent_ids` — agents skipped strictly during DAG construction.
- `favorite_models` — `<provider_id>::<model_id>` entries.
- `recent_models` — up to 12 backend-persisted entries.
- `conversation_models` — map of `<conversation_id>` → `{ provider_id, model_id, orchestrator_provider_id, orchestrator_model_id }`.

## 2. Three-Stage Real DAG

When `multi_agent: true` is dispatched from `PromptComposer`, `build_orchestrated_multi_agent_nodes(...)` constructs a real DAG:

1. **`orchestrator-plan`** (`ExecutionRole::Planner`, `required: true`) — runs on the exact selected Orchestrator Model. Produces the task breakdown and acceptance checks.
2. **Active worker nodes** (all depend on `orchestrator-plan`):
   - `minimal`: `developer`
   - `standard`: `developer`, `reviewer`
   - `full`: `research`, `developer`, `reviewer`, `tester`
   - Any ID/role present in `disabled_agent_ids` is **omitted completely** and never invoked.
3. **`orchestrator-synthesize`** (`ExecutionRole::Executor`, `required: true`) — depends on all active workers (or `orchestrator-plan` if all workers are disabled). Runs on the exact selected Orchestrator Model to evaluate worker outputs and synthesize the final answer.

## 3. No Silent Fallback

If the selected orchestrator provider or an active worker's assigned provider (in `per_agent` / `auto` mode) is missing or lacks credentials, the execution fails immediately before entering `RUNNING` (`fail_before_running`) with an explicit error message. It never substitutes a hardcoded provider or model.

## 4. IPC Commands

- `get_orchestration_config`
- `save_orchestration_config`
- `toggle_favorite_model`
- `record_recent_model`
- `set_conversation_model`
