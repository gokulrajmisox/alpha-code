# ALPHA CORE — Cross-Subsystem Integration

This document defines how **ALPHA MEMORY**, **ALPHA VISION 2.0**, **PROJECT → PRODUCT**, **ALPHA SWARM**, and the existing `alpha` daemon connect through **ALPHA CORE** without duplicating orchestration engines.

---

## 1. Crate Dependency DAG

```mermaid
flowchart LR
  PLAN["alpha-plan"] --> SWARM["alpha-swarm-core"]
  MEM["alpha-memory"] --> PROD["alpha-product"]
  PLAN --> PROD
  SWARM --> PROD
  PLAN --> VIS["alpha-vision"]
  SWARM --> VIS
  MEM --> TAURI["desktop/src-tauri"]
  PROD --> TAURI
  SWARM --> TAURI
  TAURI -->|"Named Pipe NDJSON"| DAEMON["alpha serve daemon"]
  TAURI -->|"HTTP 127.0.0.1:8791"| VIS_SRV["alpha-vision ui_server"]
```

- **No duplicate orchestrators:** `alpha-product` compiles approved roadmap items directly into `alpha_plan::VersionedPlan` and reuses `alpha_swarm_core::RetryPolicy`.
- **No invented daemon protocol commands:** `desktop/src-tauri/src/daemon_client.rs` preserves the exact verified `alpha-protocol` Named Pipe commands (`comm_list_swarms`, `comm_list`, `comm_status`, `comm_summary`, `comm_plan_status`, `comm_read`, `comm_message`, `comm_stop`, `comm_task_control`).

---

## 2. Implemented End-to-End Scenarios (`crates/alpha-product/src/store.rs`)

### Scenario A — Repository Understanding (`run_scenario_a_repo_understanding`)
1. `alpha_memory::ingest_repository` indexes code, redacts secrets, builds FTS5 + vectors (when configured), and extracts the knowledge graph.
2. `alpha_product::discover_project` inspects manifests, scripts, tests, docs, CI, licenses, and debt markers.
3. `build_product_definition` + `build_architecture_report` + `build_default_roadmap` persist `<ALPHA_HOME>/product/<project_id>.json`.
4. Architecture overview is stored in semantic memory.
5. `assemble_agent_context` returns initial grounded citations within the token budget.

### Scenario B — Autonomous Task Preparation (`run_scenario_b_prepare_task_execution`)
1. Validates the roadmap item is human-approved.
2. Assembles separate budget-bounded memory contexts for `architect` and `developer`.
3. Writes `owns_task` and `modifies_file` edges into the SQLite knowledge graph.

### Scenario C — Desktop Verification Attachment (`record_scenario_c_vision_verification`)
1. Attaches an actual `AttachedVisionVerification` outcome from ALPHA VISION 2.0 to a roadmap item.
2. Updates the item's `UxVerification` quality gate (`Passed` / `Failed`) with evidence.
3. Persists an episodic memory record for future recall.

### Scenario D — Context-Aware Failure Recovery (`run_scenario_d_failure_recovery`)
1. Persists the failure event in episodic memory (subject to `store_episodic` privacy policy).
2. Queries similar historical failure records from `alpha-memory`.
3. Assembles bounded recovery context including failure patterns.
4. Evaluates `alpha_swarm_core::RetryPolicy` (`max_attempts`, `compute_backoff_delay_ms`) returning `schedule_retry` or `moved_to_dead_letter`.

---

## 3. Verification Evidence

All four scenarios (A, B, C, D) execute end-to-end against isolated temporary directories and SQLite databases in `crates/alpha-product/tests/product_integration_tests.rs` (`scenarios_a_b_c_d_end_to_end_lifecycle`).
