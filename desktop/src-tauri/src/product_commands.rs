//! Real Tauri IPC commands backed directly by `alpha_product::ProductLifecycleEngine`
//! and the Scenarios A-D ALPHA CORE integration workflows.

use crate::alpha_home;
use crate::memory_commands::open_memory_engine;
use crate::AppState;
use alpha_product::{
    AttachedVisionVerification, DocKind, IntakeMode, ProductLifecycleEngine, ProductWorkspaceState,
    QualityGateKind, QualityGateState, RecoveryPlan, RoadmapValidation, ScenarioAResult,
    ScenarioBTaskPackage, evaluate_release_readiness, record_scenario_c_vision_verification,
    run_scenario_a_repo_understanding, run_scenario_b_prepare_task_execution,
    run_scenario_d_failure_recovery, validate_roadmap,
};
use alpha_swarm_core::RetryPolicy;
use std::path::PathBuf;
use tauri::State;

fn product_engine() -> ProductLifecycleEngine {
    ProductLifecycleEngine::new(&alpha_home())
}

#[tauri::command]
pub fn product_list_workspaces() -> Result<Vec<ProductWorkspaceState>, String> {
    product_engine().list().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn product_get_workspace(project_id: String) -> Result<Option<ProductWorkspaceState>, String> {
    product_engine().load(&project_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn product_analyze_repository(
    state: State<'_, AppState>,
    path: String,
    intake_mode: Option<IntakeMode>,
    idea_summary: Option<String>,
) -> Result<ScenarioAResult, String> {
    let memory = open_memory_engine(&state)?;
    let product = product_engine();
    let root = PathBuf::from(path);
    let mode = intake_mode.unwrap_or(IntakeMode::ExistingRepository);

    tokio::task::spawn_blocking(move || {
        let mut res = run_scenario_a_repo_understanding(&memory, &product, &root, mode, None)
            .map_err(|e| e.to_string())?;
        if let Some(idea) = idea_summary.filter(|s| !s.trim().is_empty()) {
            res.product_state = product
                .analyze_repository(&res.project_id, &root, mode, Some(idea))
                .map_err(|e| e.to_string())?;
        }
        Ok(res)
    })
    .await
    .map_err(|e| format!("Product discovery worker failed: {e}"))?
}

#[tauri::command]
pub fn product_approve_roadmap_item(
    project_id: String,
    item_id: String,
    approved: bool,
    priority: Option<u8>,
) -> Result<ProductWorkspaceState, String> {
    product_engine()
        .approve_item(&project_id, &item_id, approved, priority)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn product_update_quality_gate(
    project_id: String,
    item_id: String,
    gate: QualityGateKind,
    gate_state: QualityGateState,
    evidence: Option<String>,
) -> Result<ProductWorkspaceState, String> {
    product_engine()
        .set_quality_gate(&project_id, &item_id, gate, gate_state, evidence)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn product_validate_roadmap(project_id: String) -> Result<RoadmapValidation, String> {
    let state = product_engine()
        .load(&project_id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("Product workspace not found: {project_id}"))?;
    Ok(validate_roadmap(&state.roadmap))
}

#[tauri::command]
pub fn product_export_plan(project_id: String) -> Result<serde_json::Value, String> {
    let plan = product_engine()
        .export_plan(&project_id)
        .map_err(|e| e.to_string())?;
    Ok(serde_json::json!({
        "version": plan.version,
        "item_count": plan.items.len(),
        "items": plan.items,
    }))
}

#[tauri::command]
pub fn product_generate_doc(
    project_id: String,
    kind: DocKind,
) -> Result<(ProductWorkspaceState, String), String> {
    product_engine()
        .generate_doc(&project_id, kind)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn product_evaluate_release(
    project_id: String,
    artifact_paths: Option<Vec<String>>,
    signing_configured: Option<bool>,
) -> Result<alpha_product::ReleaseReadinessReport, String> {
    let state = product_engine()
        .load(&project_id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("Product workspace not found: {project_id}"))?;
    let owned: Vec<PathBuf> = artifact_paths
        .unwrap_or_default()
        .into_iter()
        .map(PathBuf::from)
        .collect();
    let refs: Vec<&std::path::Path> = owned.iter().map(PathBuf::as_path).collect();
    Ok(evaluate_release_readiness(
        &state.discovery,
        &state.roadmap,
        &refs,
        signing_configured.unwrap_or(false),
    ))
}

#[tauri::command]
pub fn product_prepare_task_context(
    state: State<'_, AppState>,
    project_id: String,
    item_id: String,
) -> Result<ScenarioBTaskPackage, String> {
    let memory = open_memory_engine(&state)?;
    let product = product_engine();
    run_scenario_b_prepare_task_execution(&memory, &product, &project_id, &item_id, None)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn product_attach_vision_verification(
    state: State<'_, AppState>,
    project_id: String,
    item_id: String,
    verification: AttachedVisionVerification,
) -> Result<ProductWorkspaceState, String> {
    let memory = open_memory_engine(&state)?;
    let product = product_engine();
    record_scenario_c_vision_verification(&memory, &product, &project_id, &item_id, verification)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn product_plan_failure_recovery(
    state: State<'_, AppState>,
    project_id: String,
    task_id: String,
    error_message: String,
    attempt: u32,
) -> Result<RecoveryPlan, String> {
    let memory = open_memory_engine(&state)?;
    let policy = RetryPolicy::default();
    run_scenario_d_failure_recovery(
        &memory,
        &project_id,
        &task_id,
        &error_message,
        attempt,
        &policy,
        None,
    )
    .map_err(|e| e.to_string())
}
